//! `ai commit-split` and `ai commit-split-apply`: the plan and the commits as separate steps, so
//! a plan can be read and edited between them. Changes are numbered from 1. The plan carries
//! what it was made from, and applying it checks that this is still what is there.

use std::io::Read as _;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ai::{ai_error, diff_preview, dry, send, with_cost};
use crate::ai;
use crate::ai::context::Limits;
use crate::ai::tasks::split_commits as task;
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::git::repo::Repo;
use crate::git::runner::Progress;
use crate::git::split_commits::{Group, SplitError, Work, check};

fn split_error(e: SplitError) -> CliError {
    let words = e.to_string();
    let not_now = |code| CliError::new(exit::PRECONDITION, code, words.clone());
    match e {
        SplitError::Git(e) => CliError::git(e),
        SplitError::Unfinished => not_now("operation_in_progress"),
        SplitError::Conflicts => not_now("conflicts"),
        SplitError::Nothing => not_now("nothing_to_commit"),
        SplitError::Changed => {
            not_now("plan_outdated").hint("make a new plan with `git-eze-cli ai commit-split`")
        }
        _ => CliError::usage("bad_plan", words),
    }
}

/// The changes by number, as a plan lists them.
fn listed(work: &Work) -> Value {
    let one = |id: usize| match work.piece(id) {
        Some((n, of)) => json!({"id": id + 1, "path": work.path(id), "part": n, "parts": of}),
        None => json!({"id": id + 1, "path": work.path(id)}),
    };
    (0..work.changes.len()).map(one).collect()
}

fn left(work: &Work, groups: &[Group]) -> Vec<usize> {
    (0..work.changes.len())
        .filter(|id| !groups.iter().any(|g| g.changes.contains(id)))
        .map(|id| id + 1)
        .collect()
}

fn as_json(work: &Work, groups: &[Group]) -> Value {
    let commits: Vec<Value> = groups
        .iter()
        .map(|g| {
            let ids: Vec<usize> = g.changes.iter().map(|c| c + 1).collect();
            json!({"message": g.message, "changes": ids})
        })
        .collect();
    json!({
        "branch": work.branch,
        "base": work.base,
        "staged": work.staged,
        "tree": work.tree,
        "changes": listed(work),
        "commits": commits,
        "left": left(work, groups),
    })
}

fn in_words(work: &Work, groups: &[Group]) -> String {
    let name = |id: usize| match work.piece(id) {
        Some((n, of)) => format!("  {}: {} (part {n} of {of})", id + 1, work.path(id)),
        None => format!("  {}: {}", id + 1, work.path(id)),
    };
    let mut out = Vec::new();
    for (n, g) in groups.iter().enumerate() {
        out.push(format!("Commit {}: {}", n + 1, g.message));
        out.extend(g.changes.iter().map(|c| name(*c)));
    }
    let left = left(work, groups);
    if !left.is_empty() {
        out.push("Stays uncommitted:".into());
        out.extend(left.iter().map(|id| name(id - 1)));
    }
    out.join("\n")
}

pub async fn plan(cx: &Context) -> Result<Outcome, CliError> {
    let (settings, repo) = cx.open().await?;
    let conventional = ai::conventional(&settings.ai, &settings.repo(&repo.root).ai);
    let work = repo.read_work().await.map_err(split_error)?;
    if work.changes.is_empty() {
        return Err(split_error(SplitError::Nothing));
    }
    let input = task::gather(&repo, &work, &Limits::default(), conventional)
        .await
        .map_err(CliError::git)?;
    if input.offered.is_empty() {
        let none = "none of the changes can be sent";
        return Err(CliError::new(exit::PRECONDITION, "not_sent", none)
            .with_data(json!({"skipped": input.prepared.skipped})));
    }
    let ready = ai::ready(&settings, Some(&repo.root), &cx.log)
        .await
        .map_err(ai_error)?;
    plan_with(&ready, &work, &input, cx).await
}

async fn plan_with(
    ready: &ai::Ready,
    work: &Work,
    input: &task::Input,
    cx: &Context,
) -> Result<Outcome, CliError> {
    let (what, data) = diff_preview(&input.prepared);
    let Some((v, cost)) = send(ready, &task::request(input), what, data.clone(), cx).await? else {
        return Ok(dry(data));
    };
    let groups = task::parse(&v, &input.offered).map_err(ai_error)?;
    let plan = with_cost(as_json(work, &groups), cost);
    Ok(Outcome::new(plan, in_words(work, &groups)))
}

#[derive(Deserialize)]
struct Plan {
    branch: Option<String>,
    base: Option<String>,
    staged: String,
    tree: String,
    changes: Value,
    commits: Vec<PlannedCommit>,
}

#[derive(Deserialize)]
struct PlannedCommit {
    message: String,
    changes: Vec<usize>,
}

/// Reads a plan, alone or as the `data` of `ai commit-split --json`.
fn parse_plan(text: &str) -> Result<Plan, CliError> {
    let bad = |e: serde_json::Error| {
        CliError::usage("bad_plan", format!("the plan cannot be read: {e}"))
            .hint("give the JSON of `git-eze-cli ai commit-split --json --yes`")
    };
    let mut v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(bad)?;
    if v.get("commits").is_none()
        && let Some(data) = v.get_mut("data")
    {
        v = data.take();
    }
    serde_json::from_value(v).map_err(bad)
}

/// The groups of a plan, if it is about the work as it is now.
fn groups_of(plan: Plan, work: &Work) -> Result<Vec<Group>, SplitError> {
    let same_place = plan.branch == work.branch && plan.base == work.base;
    let same_files = plan.staged == work.staged && plan.tree == work.tree;
    if !same_place || !same_files || plan.changes != listed(work) {
        return Err(SplitError::Changed);
    }
    let mut groups = Vec::new();
    for c in plan.commits {
        let ids = c.changes.iter().map(|id| id.checked_sub(1));
        groups.push(Group {
            message: c.message,
            changes: ids.collect::<Option<_>>().ok_or(SplitError::Unknown(0))?,
        });
    }
    check(&groups, work.changes.len())?;
    Ok(groups)
}

pub async fn apply(file: &str, cx: &Context) -> Result<Outcome, CliError> {
    let read = match file {
        "-" => {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text).map(|_| text)
        }
        path => std::fs::read_to_string(path),
    };
    let text =
        read.map_err(|e| CliError::new(exit::NOT_FOUND, "no_plan", format!("{file}: {e}")))?;
    let plan = parse_plan(&text)?;
    let (_, repo) = cx.open().await?;
    apply_to(&repo, plan, cx).await
}

async fn apply_to(repo: &Repo, plan: Plan, cx: &Context) -> Result<Outcome, CliError> {
    let work = repo.read_work().await.map_err(split_error)?;
    let groups = groups_of(plan, &work).map_err(split_error)?;
    let left = left(&work, &groups);
    let what = format!("this makes {} commit(s)", groups.len());
    let mut preview = json!({"commits": as_json(&work, &groups)["commits"], "left": left});
    cx.confirm(what.clone(), preview.clone())?;
    if cx.dry_run {
        preview["dry_run"] = json!(true);
        let words = format!("dry run: the plan fits; {what}");
        return Ok(Outcome::new(preview, words));
    }
    let made = repo
        .commit_groups(&work, &groups, &Progress::default())
        .await
        .map_err(split_error)?;
    let n = made.commits.len();
    match made.stopped {
        None => {
            let data = json!({"commits": made.commits, "left": left});
            Ok(Outcome::new(data, format!("made {n} commit(s)")))
        }
        Some(e) => Err(CliError::git(e)
            .hint(format!(
                "{n} of {} commits were made and stay; everything else is still uncommitted",
                groups.len()
            ))
            .with_data(json!({"commits": made.commits}))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::fake::FakeClaude;
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{git, init, user_repo};

    fn cx(yes: bool, dry_run: bool) -> Context {
        Context {
            repo_arg: None,
            log: crate::git::CommandLog::default(),
            echo: false,
            yes,
            dry_run,
            interactive_auth: false,
            quiet_progress: true,
        }
    }

    #[test]
    fn a_plan_is_made_then_applied_as_it_was_edited() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("r");
        std::fs::create_dir(&d).unwrap();
        init(&d);
        for f in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(d.join(f), "hello\n").unwrap();
        }
        let repo = user_repo(&d);
        let work = repo.read_work().wait().unwrap();
        let limits = Limits::default();
        let input = task::gather(&repo, &work, &limits, false);
        let input = input.wait().unwrap();
        let fake = FakeClaude::new();
        let answer = json!({"type": "result", "subtype": "success", "is_error": false,
        "duration_ms": 1, "structured_output": {"commits": [
            {"changes": [2], "subject": "Add b", "body": ""},
            {"changes": [1, 2], "subject": "Add a", "body": "Why"},
        ]}});
        fake.reply(&format!("{answer}\n"));
        let ready = ai::Ready {
            provider: ai::Backend::Program(ai::claude::ClaudeCli {
                program: fake.program.clone(),
                profile: ai::Profile::default(),
                app_dir: fake.dir.path().join("work"),
                repo_dir: Some(d.clone()),
                cap_cost: false,
                log: repo.git.log.clone(),
            }),
            sign_in: ai::SignIn::default(),
            missing_profile: None,
        };
        let refused = plan_with(&ready, &work, &input, &cx(false, false)).wait();
        assert_eq!(refused.err().unwrap().exit, exit::NEEDS_CONFIRM);
        assert_eq!(fake.args(), "", "nothing was sent without --yes");
        let made = plan_with(&ready, &work, &input, &cx(true, false)).wait();
        let mut plan = made.unwrap_or_else(|e| panic!("{}", e.message)).data;
        assert_eq!(plan["commits"][1]["changes"], json!([1]));
        assert_eq!(plan["left"], json!([3]));

        plan["commits"][0]["message"] = json!("Add the b file");
        let text = json!({"ok": true, "data": plan}).to_string();
        let apply = |yes, dry| {
            let Ok(plan) = parse_plan(&text) else {
                panic!("the plan was not read")
            };
            apply_to(&repo, plan, &cx(yes, dry)).wait()
        };
        assert_eq!(apply(false, false).err().unwrap().exit, exit::NEEDS_CONFIRM);
        assert_eq!(apply(true, true).ok().unwrap().data["dry_run"], true);
        assert_eq!(repo.read_work().wait().unwrap(), work, "still untouched");
        // Another branch at the same commit is not where the plan was made.
        let branch = git(&d, &["symbolic-ref", "HEAD"]);
        git(&d, &["symbolic-ref", "HEAD", "refs/heads/other"]);
        assert_eq!(apply(true, false).err().unwrap().code, "plan_outdated");
        git(&d, &["symbolic-ref", "HEAD", branch.trim()]);
        let done = apply(true, false).ok().unwrap();
        assert_eq!(done.data["commits"].as_array().unwrap().len(), 2);
        assert_eq!(done.data["left"], json!([3]));
        let log = git(&d, &["log", "--format=%s", "--reverse"]);
        assert_eq!(log.trim(), "Add the b file\nAdd a");
        // The plan was about work that is committed now.
        assert_eq!(apply(true, false).err().unwrap().code, "plan_outdated");
    }

    #[test]
    fn a_plan_that_names_a_change_twice_or_wrongly_is_refused() {
        let work = Work {
            staged: "s".into(),
            tree: "t".into(),
            files: vec![],
            changes: vec![Default::default(); 2],
            branch: None,
            base: None,
        };
        let with = |commits: Value| {
            let v = json!({"base": null, "staged": "s", "tree": "t", "changes": listed(&work),
                "commits": commits});
            groups_of(parse_plan(&v.to_string()).ok().unwrap(), &work)
        };
        assert!(with(json!([{"message": "a", "changes": [1, 2]}])).is_ok());
        for bad in [
            json!([]),
            json!([{"message": "a", "changes": [0]}]),
            json!([{"message": "a", "changes": [3]}]),
            json!([{"message": "a", "changes": [1]}, {"message": "b", "changes": [1]}]),
            json!([{"message": " ", "changes": [1]}]),
        ] {
            assert!(with(bad.clone()).is_err(), "{bad}");
        }
        assert!(parse_plan("{}").is_err() && parse_plan("no").is_err());
    }
}
