//! Everyday ease (N2): stacked branches (`stack ...`), saved views (`view ...`), commit message
//! help (`commit-help`), "what happened here?" (`why`) and the guided bisect (`bisect ...`), each
//! the same typed function the app calls.

use serde_json::{Value, json};

use crate::cli::args::{BisectCmd, StackCmd, ViewCmd};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::groups::sync::OrConflict;
use crate::cli::output::{CliError, Outcome};
use crate::git::stack::{self, Stack};

fn stack_json(s: &Stack) -> Value {
    json!({"base": s.base, "branches": s.branches})
}

fn not_in_stack(branch: &str) -> CliError {
    CliError::new(
        exit::NOT_FOUND,
        "no_stack",
        format!("{branch} is in no stack here (see `stack list`, `stack mark`)"),
    )
}

/// The base a new stack grows from when none is given: `main`, else `master`.
async fn default_base(repo: &crate::git::repo::Repo) -> Option<String> {
    for b in ["main", "master"] {
        let found = repo
            .git
            .run_async(
                [
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("refs/heads/{b}"),
                ],
                crate::git::Mode::Background,
            )
            .await
            .is_ok();
        if found {
            return Some(b.to_string());
        }
    }
    None
}

pub async fn stack(cmd: &StackCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (file, mut settings) = cx.settings()?;
    let repo = cx.repo(&settings).await?;
    let legacy = settings.repo(&repo.root).stacks;
    let stacks = repo.migrate_stacks(&legacy).await.map_err(CliError::git)?;
    if !legacy.is_empty() && !cx.dry_run {
        settings.update_repo(&repo.root, |p| p.stacks.clear());
        crate::cli::groups::repo::save(cx, &file, &settings)?;
    }
    let find = |b: &str| {
        stacks
            .iter()
            .find(|s| s.holds(b))
            .cloned()
            .ok_or_else(|| not_in_stack(b))
    };
    match cmd {
        StackCmd::List => {
            let human = stacks
                .iter()
                .map(|s| format!("{} → {}", s.base, s.branches.join(" → ")))
                .collect::<Vec<_>>()
                .join("\n");
            let rows: Vec<Value> = stacks.iter().map(stack_json).collect();
            Ok(Outcome::new(json!({ "stacks": rows }), human))
        }
        StackCmd::Mark { top, base } => {
            crate::cli::groups::history::commit_of(&repo, top).await?;
            let base = match base.clone() {
                Some(b) => Some(b),
                None => default_base(&repo).await,
            };
            let base = match base {
                Some(b) => b,
                None => {
                    return Err(CliError::usage(
                        "missing_base",
                        "no main or master branch: pass --base",
                    ));
                }
            };
            let st = repo
                .detect_stack(&base, top)
                .await
                .map_err(CliError::git)?
                .ok_or_else(|| {
                    CliError::new(
                        exit::PRECONDITION,
                        "not_a_chain",
                        format!(
                            "the branches from {base} to {top} are not one on top of the other"
                        ),
                    )
                })?;
            let data = json!({"stack": stack_json(&st), "dry_run": cx.dry_run});
            let human = format!("stack: {} → {}", st.base, st.branches.join(" → "));
            repo.mark_stack(&st).await.map_err(CliError::git)?;
            Ok(Outcome::new(data, human))
        }
        StackCmd::Forget { branch } => {
            let st = find(branch)?;
            repo.forget_stack_chain(&st).await.map_err(CliError::git)?;
            Ok(Outcome::new(
                json!({"forgotten": branch, "dry_run": cx.dry_run}),
                format!("forgot the stack holding {branch}"),
            ))
        }
        StackCmd::Rebase { branch } => {
            let st = find(branch)?;
            let data = json!({"stack": stack_json(&st), "dry_run": cx.dry_run});
            cx.confirm(
                format!(
                    "this rewrites {} (each is backed up first)",
                    st.branches.join(", ")
                ),
                data.clone(),
            )?;
            repo.rebase_stack(&st).await.or_conflict(&repo).await?;
            Ok(Outcome::new(
                data,
                format!("rebased {} onto {}", st.branches.join(", "), st.base),
            ))
        }
        StackCmd::Push { branch, remote } => {
            let st = find(branch)?;
            let data = json!({"stack": stack_json(&st), "remote": remote, "dry_run": cx.dry_run});
            cx.confirm(
                format!(
                    "this replaces {} on {remote} (with a lease)",
                    st.branches.join(", ")
                ),
                data.clone(),
            )?;
            repo.push_stack(&st, remote).await.map_err(CliError::git)?;
            Ok(Outcome::new(
                data,
                format!("pushed {}", st.branches.join(", ")),
            ))
        }
        StackCmd::Pr { branch } => {
            let st = find(branch)?;
            let (forge, _, _) = crate::cli::groups::github::open_forge(cx).await?;
            stack_pr_with(forge.as_ref(), &st).await
        }
    }
}

/// `stack pr` against a ready forge (a fake in tests).
pub async fn stack_pr_with(
    forge: &dyn crate::forge::Forge,
    st: &Stack,
) -> Result<Outcome, CliError> {
    let opened = stack::open_change_requests(forge, st)
        .await
        .map_err(CliError::git)?;
    let rows: Vec<Value> = opened
        .iter()
        .map(|o| match o {
            stack::Opened::Created { head, base, url } => {
                json!({"head": head, "base": base, "url": url, "created": true})
            }
            stack::Opened::Existing { head, number } => {
                json!({"head": head, "number": number, "created": false})
            }
        })
        .collect();
    let human = opened
        .iter()
        .map(|o| match o {
            stack::Opened::Created { head, url, .. } => format!("{head}: {url}"),
            stack::Opened::Existing { head, number } => format!("{head}: #{number} (already open)"),
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Outcome::new(json!({ "layers": rows }), human))
}

/// `commit-help`: the commit types, issue key and template the commit box offers (the command palette in the app), for this repository and branch.
pub async fn commit_help(
    ty: Option<&str>,
    summary: &str,
    cx: &Context,
) -> Result<Outcome, CliError> {
    use crate::app::commit_help as ch;
    let (_, repo) = cx.open().await?;
    if let Some(t) = ty
        && !ch::TYPES.iter().any(|(k, _)| *k == t)
    {
        return Err(CliError::usage(
            "bad_type",
            format!("--type must be one of the conventional types, not {t}"),
        ));
    }
    let branch = repo.status().await.map_err(CliError::git)?.branch.head;
    let key = branch.as_deref().and_then(ch::issue_key);
    let template = repo
        .commit_template()
        .await
        .and_then(|t| ch::template_text(&t));
    let shaped = ty.map(|t| ch::with_type(summary, t));
    let types: Vec<Value> = ch::TYPES
        .iter()
        .map(|(t, w)| json!({"type": t, "what": w}))
        .collect();
    let human = match &shaped {
        Some(s) => s.clone(),
        None => {
            let mut lines: Vec<String> = ch::TYPES
                .iter()
                .map(|(t, w)| format!("{t:<9} {w}"))
                .collect();
            if let Some(k) = &key {
                lines.push(format!("issue key: {k}"));
            }
            if template.is_some() {
                lines.push("commit template: set".into());
            }
            lines.join("\n")
        }
    };
    Ok(Outcome::new(
        json!({
            "types": types,
            "issue_key": key,
            "prefill": ch::prefill(branch.as_deref()),
            "template": template,
            "summary": shaped,
        }),
        human,
    ))
}

fn view_json(v: &crate::app::views::SavedView) -> Value {
    json!({
        "name": v.name,
        "only": v.only,
        "hide": v.hide,
        "author": v.author,
        "since_days": v.since_days,
        "since": v.since,
        "until": v.until,
        "first_parent": v.first_parent,
        "merges_only": v.merges_only,
    })
}

pub async fn view(cmd: &ViewCmd, cx: &Context) -> Result<Outcome, CliError> {
    use crate::app::views::{self, SavedView};
    let (file, mut settings) = cx.settings()?;
    let repo = cx.repo(&settings).await?;
    let saved = settings.repo(&repo.root).views;
    let find = |name: &str| {
        saved
            .iter()
            .find(|v| v.name == name)
            .cloned()
            .ok_or_else(|| {
                CliError::new(
                    exit::NOT_FOUND,
                    "no_view",
                    format!("there is no saved view named {name} (see `view list`)"),
                )
            })
    };
    match cmd {
        ViewCmd::List => {
            let human = saved
                .iter()
                .map(|v| v.name.clone())
                .collect::<Vec<_>>()
                .join("\n");
            let rows: Vec<Value> = saved.iter().map(view_json).collect();
            Ok(Outcome::new(json!({ "views": rows }), human))
        }
        ViewCmd::Save {
            name,
            only,
            hide,
            author,
            since_days,
            first_parent,
            merges_only,
        } => {
            if name.trim().is_empty() {
                return Err(CliError::usage("missing_name", "name the view"));
            }
            let v = SavedView {
                name: name.clone(),
                only: only.clone(),
                hide: hide.clone(),
                author: author.clone(),
                since_days: *since_days,
                first_parent: *first_parent,
                merges_only: *merges_only,
                ..Default::default()
            };
            let data = json!({"view": view_json(&v), "dry_run": cx.dry_run});
            settings.update_repo(&repo.root, |p| {
                p.views.retain(|o| o.name != v.name);
                p.views.push(v);
            });
            crate::cli::groups::repo::save(cx, &file, &settings)?;
            Ok(Outcome::new(data, format!("saved the view {name}")))
        }
        ViewCmd::Delete { name } => {
            find(name)?;
            settings.update_repo(&repo.root, |p| p.views.retain(|o| &o.name != name));
            crate::cli::groups::repo::save(cx, &file, &settings)?;
            Ok(Outcome::new(
                json!({"deleted": name, "dry_run": cx.dry_run}),
                format!("deleted the view {name}"),
            ))
        }
        ViewCmd::Show { name, limit } => {
            let v = find(name)?;
            let refs: Vec<String> = repo
                .refs()
                .await
                .map_err(CliError::git)?
                .iter()
                .filter_map(|r| match r.kind {
                    crate::git::refs::RefKind::Tag => Some(format!("refs/tags/{}", r.name)),
                    _ => crate::app::repo_view::full_branch_ref(r),
                })
                .collect();
            let walk = v.to_walk(&refs, views::today(), settings.show_private_refs);
            let commits = repo
                .log_page_with(&walk, 0, *limit, &[])
                .await
                .map_err(CliError::git)?;
            let human = commits
                .iter()
                .map(|c| {
                    format!(
                        "{} {}",
                        crate::git::oid::short(&c.id, repo.abbrev),
                        c.subject
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            let rows: Vec<Value> = commits
                .iter()
                .map(|c| json!({"id": c.id, "subject": c.subject, "author": c.author_name}))
                .collect();
            Ok(Outcome::new(
                json!({"view": view_json(&v), "commits": rows}),
                human,
            ))
        }
    }
}

/// `why PATH LINE`: the same reads as the app's "What happened here?" panel. The change
/// request's title comes from the provider only when one is set up; its number from git alone.
pub async fn why(path: &str, line: u32, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    if line == 0 {
        return Err(CliError::usage("bad_line", "lines are numbered from 1"));
    }
    let history = repo
        .line_history(path, line, line, 50)
        .await
        .map_err(CliError::git)?;
    let number = match history.first() {
        Some(c) => repo.change_request_of(&c.id).await.map_err(CliError::git)?,
        None => None,
    };
    let detail = match number {
        Some(n) => match crate::cli::groups::github::open_forge(cx).await {
            Ok((forge, _, _)) => forge.change_request(n).await.ok(),
            Err(_) => None,
        },
        None => None,
    };
    let rows: Vec<Value> = history
        .iter()
        .map(|c| json!({"id": c.id, "author": c.author, "time": c.time, "subject": c.subject}))
        .collect();
    let mut human: Vec<String> = history
        .iter()
        .map(|c| {
            format!(
                "{} {} ({})",
                crate::git::oid::short(&c.id, repo.abbrev),
                c.subject,
                c.author
            )
        })
        .collect();
    if let Some(n) = number {
        human.insert(
            0,
            match &detail {
                Some(d) => format!("brought in by #{n}: {} {}", d.title, d.url),
                None => format!("brought in by #{n}"),
            },
        );
    }
    Ok(Outcome::new(
        json!({
            "path": path,
            "line": line,
            "history": rows,
            "change_request": number.map(|n| json!({
                "number": n,
                "title": detail.as_ref().map(|d| d.title.clone()),
                "url": detail.as_ref().map(|d| d.url.clone()),
            })),
        }),
        human.join("\n"),
    ))
}

pub async fn bisect(cmd: &BisectCmd, cx: &Context) -> Result<Outcome, CliError> {
    use crate::git::bisect::Mark;
    let (_, repo) = cx.open().await?;
    let not_running = || {
        CliError::new(
            exit::PRECONDITION,
            "not_bisecting",
            "no bisect is running (start one with `bisect start BAD GOOD`)",
        )
    };
    let mark = async |m: Mark, rev: &Option<String>| -> Result<(), CliError> {
        if !repo.bisecting().await {
            return Err(not_running());
        }
        if let Some(r) = rev {
            crate::cli::groups::history::commit_of(&repo, r).await?;
        }
        repo.bisect_mark(m, rev.as_deref())
            .await
            .map_err(CliError::git)?;
        Ok(())
    };
    match cmd {
        BisectCmd::Start { bad, good } => {
            if repo.bisecting().await {
                return Err(CliError::new(
                    exit::PRECONDITION,
                    "bisecting",
                    "a bisect is already running (see `bisect status`, `bisect reset`)",
                ));
            }
            crate::cli::groups::history::commit_of(&repo, bad).await?;
            crate::cli::groups::history::commit_of(&repo, good).await?;
            repo.bisect_start(bad, good).await.map_err(CliError::git)?;
        }
        BisectCmd::Good { rev } => mark(Mark::Good, rev).await?,
        BisectCmd::Bad { rev } => mark(Mark::Bad, rev).await?,
        BisectCmd::Skip { rev } => mark(Mark::Skip, rev).await?,
        BisectCmd::Status => {}
        BisectCmd::Run { command } => {
            if !repo.bisecting().await {
                return Err(not_running());
            }
            repo.bisect_run(command).await.map_err(CliError::git)?;
        }
        BisectCmd::Reset => {
            if !repo.bisecting().await {
                return Ok(Outcome::new(
                    json!({"bisecting": false, "changed": false}),
                    "no bisect is running",
                ));
            }
            repo.bisect_reset().await.map_err(CliError::git)?;
        }
    }
    let st = repo.bisect_state().await.map_err(CliError::git)?;
    let short = |id: &str| crate::git::oid::short(id, repo.abbrev).to_string();
    let human = match &st {
        None => "no bisect is running".to_string(),
        Some(b) => match (&b.found, &b.current) {
            (Some(f), _) => format!("{} is the first commit with the problem", short(f)),
            (None, Some(c)) => format!(
                "{} commits left, about {} steps; testing {}",
                b.remaining,
                b.steps,
                short(c)
            ),
            (None, None) => "mark one good and one bad commit".to_string(),
        },
    };
    let data = match &st {
        None => json!({"bisecting": false}),
        Some(b) => json!({
            "bisecting": true,
            "remaining": b.remaining,
            "steps": b.steps,
            "current": b.current,
            "bad": b.bad,
            "good": b.good,
            "found": b.found,
        }),
    };
    Ok(Outcome::new(data, human))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::capabilities::Capabilities;
    use crate::forge::fake::FakeForge;
    use crate::git::Wait as _;

    #[test]
    fn stack_pr_opens_each_layer_on_the_one_below() {
        let f = FakeForge::new(Capabilities::ALL);
        let st = Stack {
            base: "main".into(),
            branches: vec!["a".into(), "b".into()],
        };
        let out = stack_pr_with(&f, &st).wait().unwrap();
        assert_eq!(
            f.calls(),
            ["change_requests", "create a -> main", "create b -> a"]
        );
        assert_eq!(out.data["layers"][1]["base"], "a");
    }
}
