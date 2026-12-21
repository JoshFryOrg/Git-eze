//! Pull requests and issues, through the repository's provider (`forge::Forge`, whichever CLI
//! it runs: gh, glab, ...) with the account the app uses for the repository (D15): the same
//! calls the app makes.
//! Nothing reads or stores a token.

use serde_json::{Value, json};

use crate::app::github_state::{PrFilter, filter_prs};
use crate::cli::args::{AccountCmd, IssueCmd, NotificationsCmd, PrCmd, RunCmd};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use std::sync::Arc;

use crate::forge::github::{self, Availability};
use crate::forge::{ChangeRequest as PullRequest, CheckState, Forge, ForgeKind, Target};

fn state_word(s: CheckState) -> &'static str {
    match s {
        CheckState::None => "none",
        CheckState::Neutral => "neutral",
        CheckState::Pass => "pass",
        CheckState::Pending => "pending",
        CheckState::Fail => "fail",
    }
}

/// The repository's provider (through `forge::Target`, the account the app uses for it), and
/// who it is signed in as; refused in plain terms when origin has no provider, its CLI is missing
/// or nobody is signed in.
pub(crate) async fn open_forge(
    cx: &Context,
) -> Result<(Arc<dyn Forge>, String, crate::git::repo::Repo), CliError> {
    let (settings, repo) = cx.open().await?;
    let rf = repo.origin_forge(&settings.forge_hosts).await;
    if !rf.kind.capabilities().change_requests || rf.repo.is_empty() {
        return Err(CliError::new(
            exit::PRECONDITION,
            "no_provider",
            "origin is not on a provider with pull requests",
        )
        .hint("set the provider for its host in Settings, Advanced, \"Provider per host\""));
    }
    let program = settings.forge_program(rf.kind);
    let data = crate::app::settings::data_dir();
    let prefs = settings.repo(&repo.root);
    let config_dir = match rf.kind {
        ForgeKind::GitHub => {
            let accounts = github::accounts::list(&program, &cx.log, data.as_deref()).await;
            match github::accounts::shown_account(&accounts, prefs.gh_account.as_ref()) {
                Some(a) => a.config_dir,
                None => github::accounts::config_dir_for(&prefs),
            }
        }
        kind => crate::forge::accounts::chosen_dir(kind, &prefs, data.as_deref()),
    };
    let target = Target {
        kind: rf.kind,
        program,
        dir: repo.root.clone(),
        log: cx.log.clone(),
        repo: rf.repo,
        host: rf.host,
        config_dir,
    };
    let cli = crate::forge::signin::cli_name(rf.kind);
    let login = match target.availability().await {
        Availability::Ready { login } => login,
        Availability::Missing => {
            return Err(CliError::new(
                exit::TOOL_MISSING,
                "tool_missing",
                format!("{cli} is not installed"),
            )
            .hint(format!(
                "install {cli}, or set its path in Settings, Advanced, Programs"
            )));
        }
        _ => {
            if rf.kind.capabilities().git_credentials {
                return Err(CliError::new(exit::PRECONDITION, "signed_out",
                    "this provider needs a saved Git login with API access")
                    .hint("choose the repository's saved Git login in Settings > Repository > More options"));
            }
            return Err(CliError::new(
                exit::PRECONDITION,
                "signed_out",
                format!("{cli} is not signed in for this repository"),
            )
            .hint(format!(
                "run `{cli} auth login` in a terminal, or sign in from the app"
            )));
        }
    };
    Ok((target.open_with(cx.dry_run), login, repo))
}

pub async fn pr(cmd: &PrCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (gh, login, repo) = open_forge(cx).await?;
    let head = repo
        .git
        .run_async(
            ["symbolic-ref", "--short", "-q", "HEAD"],
            crate::git::Mode::Background,
        )
        .await
        .ok()
        .map(|o| String::from_utf8_lossy(&o).trim().to_string())
        .filter(|h| !h.is_empty());
    pr_with(cmd, gh.as_ref(), &login, head.as_deref(), cx.dry_run).await
}

fn pr_row(p: &PullRequest) -> Value {
    json!({"number": p.number, "title": p.title, "author": p.author.login, "draft": p.is_draft,
        "review": p.review_decision, "checks": state_word(p.checks()), "head": p.head_branch,
        "base": p.base_branch, "url": p.url, "updated_at": p.updated_at})
}

fn gh_err(e: crate::git::GitError) -> CliError {
    CliError::git(e)
}

/// The pull request commands against a ready `gh` (tests drive this with the fake gh).
pub(crate) async fn pr_with(
    cmd: &PrCmd,
    gh: &dyn Forge,
    login: &str,
    head: Option<&str>,
    dry_run: bool,
) -> Result<Outcome, CliError> {
    match cmd {
        PrCmd::List {
            assigned,
            review_requested,
            ..
        } => {
            let (filter, word) = if *assigned {
                (PrFilter::Assigned, "assigned")
            } else if *review_requested {
                (PrFilter::ReviewRequested, "review_requested")
            } else {
                (PrFilter::All, "all")
            };
            let prs = gh.change_requests().await.map_err(gh_err)?;
            let kept = filter_prs(&prs, login, filter);
            let human = kept
                .iter()
                .map(|p| format!("#{} {} ({})", p.number, p.title, p.author.login))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(
                json!({"login": login, "filter": word,
                    "pull_requests": kept.iter().map(|p| pr_row(p)).collect::<Vec<_>>()}),
                human,
            ))
        }
        PrCmd::View { number } => {
            let d = gh.change_request(*number).await.map_err(gh_err)?;
            let human = format!(
                "#{} {}\n{} -> {} ({})\n{}\n\n{}",
                d.number, d.title, d.head_branch, d.base_branch, d.state, d.url, d.body
            );
            Ok(Outcome::new(
                json!({"number": d.number, "title": d.title, "body": d.body,
                    "author": d.author.login, "state": d.state, "draft": d.is_draft,
                    "review": d.review_decision, "head": d.head_branch, "base": d.base_branch,
                    "mergeable": d.mergeable, "url": d.url,
                    "labels": d.labels.clone(),
                    "reviews": d.reviews.iter().map(|r| json!({"author": r.author.login, "state": r.state})).collect::<Vec<_>>(),
                    "commits": d.commits.iter().map(|c| json!({"id": c.id, "subject": c.subject})).collect::<Vec<_>>(),
                    "files": d.files.iter().map(|f| json!({"path": f.path, "additions": f.additions, "deletions": f.deletions})).collect::<Vec<_>>()}),
                human,
            ))
        }
        PrCmd::Checkout { number } => {
            gh.checkout(*number).await.map_err(gh_err)?;
            Ok(Outcome::new(
                json!({"number": number, "dry_run": dry_run}),
                format!("checked out #{number}"),
            ))
        }
        PrCmd::Create {
            title,
            body,
            body_file,
            base,
            draft,
        } => {
            let body = match (body, body_file) {
                (Some(b), _) => b.clone(),
                (None, Some(f)) => std::fs::read_to_string(f).map_err(|e| {
                    CliError::new(
                        exit::NOT_FOUND,
                        "not_found",
                        format!("{}: {e}", f.display()),
                    )
                })?,
                (None, None) => String::new(),
            };
            let head = head
                .ok_or_else(|| {
                    CliError::new(exit::PRECONDITION, "detached", "no branch is checked out")
                })?
                .to_string();
            let base = match base {
                Some(b) => b.clone(),
                None => gh.default_branch().await.map_err(gh_err)?,
            };
            let new = crate::forge::NewChangeRequest {
                head: head.clone(),
                base: base.clone(),
                title: title.clone(),
                body,
                draft: *draft,
                ..Default::default()
            };
            let url = gh.create_change_request(&new).await.map_err(gh_err)?;
            Ok(Outcome::new(
                json!({"url": url, "head": head, "base": base, "draft": draft, "dry_run": dry_run}),
                if url.is_empty() {
                    "pull request opened".into()
                } else {
                    url.clone()
                },
            ))
        }
        PrCmd::Checks { number } => {
            let checks = gh.checks(*number).await.map_err(gh_err)?;
            let state = crate::forge::rollup(checks.iter().map(|c| c.check_state()));
            let human = checks
                .iter()
                .map(|c| format!("{} {}", state_word(c.check_state()), c.name))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(
                json!({"number": number, "state": state_word(state),
                    "checks": checks.iter().map(|c| json!({"name": c.name, "workflow": c.pipeline,
                        "state": state_word(c.check_state()), "link": c.link})).collect::<Vec<_>>()}),
                human,
            ))
        }
        PrCmd::Timeline { number } => {
            let items = gh.timeline(*number).await.map_err(gh_err)?;
            let human = items
                .iter()
                .map(|i| {
                    format!(
                        "{} {}: {}",
                        i.created_at,
                        i.author.login,
                        i.body.lines().next().unwrap_or_default()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(
                json!({"number": number, "items": items.iter().map(timeline_row).collect::<Vec<_>>()}),
                human,
            ))
        }
        PrCmd::Comments { number } => {
            let cs = gh.review_comments(*number).await.map_err(gh_err)?;
            let ordered = crate::app::review::threads(&cs);
            let human = ordered
                .iter()
                .map(|c| {
                    let at = c
                        .line
                        .map(|l| l.to_string())
                        .unwrap_or_else(|| "outdated".into());
                    format!(
                        "{}:{at} {}: {}",
                        c.path,
                        c.author.login,
                        c.body.lines().next().unwrap_or_default()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(
                json!({"number": number, "comments": ordered.iter().map(|c| json!({
                    "id": c.id, "author": c.author.login, "path": c.path, "line": c.line,
                    "body": c.body, "suggestion": c.suggestion(), "reply_to": c.in_reply_to,
                    "url": c.url})).collect::<Vec<_>>()}),
                human,
            ))
        }
        PrCmd::Comment {
            number,
            body,
            body_file,
            path,
            line,
            start_line,
            suggest,
        } => {
            let text = match (body, body_file) {
                (Some(b), _) => b.clone(),
                (None, Some(f)) => std::fs::read_to_string(f).map_err(|e| {
                    CliError::new(
                        exit::NOT_FOUND,
                        "not_found",
                        format!("{}: {e}", f.display()),
                    )
                })?,
                (None, None) if *suggest => String::new(),
                (None, None) => {
                    return Err(CliError::new(
                        exit::USAGE,
                        "usage",
                        "the comment's text is missing",
                    )
                    .hint("pass --body TEXT or --body-file FILE"));
                }
            };
            let (Some(path), Some(line)) = (path, line) else {
                gh.comment(*number, &text).await.map_err(gh_err)?;
                return Ok(Outcome::new(
                    json!({"number": number, "path": null, "line": null, "start_line": null,
                        "suggestion": false, "dry_run": dry_run}),
                    format!("commented on #{number}"),
                ));
            };
            if !gh.capabilities().inline_comments {
                return Err(CliError::new(
                    exit::PRECONDITION,
                    "unsupported",
                    "this provider does not take comments on lines from Git-eze yet",
                ));
            }
            let head = gh.change_request(*number).await.map_err(gh_err)?.head_sha;
            let body = if *suggest {
                crate::forge::suggestion_body("", &text)
            } else {
                text
            };
            let c = crate::forge::NewReviewComment {
                path: path.clone(),
                start_line: start_line.unwrap_or(*line),
                line: *line,
                body,
                commit: head,
            };
            gh.add_review_comment(*number, &c).await.map_err(gh_err)?;
            Ok(Outcome::new(
                json!({"number": number, "path": path, "line": line, "start_line": c.start_line,
                    "suggestion": suggest, "dry_run": dry_run}),
                format!("commented on {path}:{line} of #{number}"),
            ))
        }
        PrCmd::Reply {
            number,
            id,
            body,
            body_file,
        } => {
            let text = match (body, body_file) {
                (Some(b), _) => b.clone(),
                (None, Some(f)) => std::fs::read_to_string(f).map_err(|e| {
                    CliError::new(
                        exit::NOT_FOUND,
                        "not_found",
                        format!("{}: {e}", f.display()),
                    )
                })?,
                (None, None) => {
                    return Err(CliError::new(
                        exit::USAGE,
                        "usage",
                        "the answer's text is missing",
                    )
                    .hint("pass --body TEXT or --body-file FILE"));
                }
            };
            if !gh.capabilities().review_replies {
                return Err(CliError::new(
                    exit::PRECONDITION,
                    "unsupported",
                    "this provider cannot answer a comment from Git-eze",
                ));
            }
            let cs = gh.review_comments(*number).await.map_err(gh_err)?;
            let Some(to) = cs.iter().find(|c| c.id == *id) else {
                return Err(CliError::new(
                    exit::NOT_FOUND,
                    "not_found",
                    format!("no comment {id} on a line of #{number}"),
                )
                .hint("list them with: git-eze-cli pr comments NUMBER"));
            };
            gh.reply_review_comment(*number, to, &text)
                .await
                .map_err(gh_err)?;
            Ok(Outcome::new(
                json!({"number": number, "id": id, "thread": to.in_reply_to.unwrap_or(to.id),
                    "dry_run": dry_run}),
                format!("answered comment {id} on #{number}"),
            ))
        }
        PrCmd::Labels {
            number,
            add,
            remove,
        } => {
            change_with(
                gh,
                Item::ChangeRequest(*number),
                Edits::Labels,
                add,
                remove,
                dry_run,
            )
            .await
        }
        PrCmd::Assign {
            number,
            add,
            remove,
        } => {
            change_with(
                gh,
                Item::ChangeRequest(*number),
                Edits::Assignees,
                add,
                remove,
                dry_run,
            )
            .await
        }
        PrCmd::RequestReview {
            number,
            add,
            remove,
        } => {
            change_with(
                gh,
                Item::ChangeRequest(*number),
                Edits::Reviewers,
                add,
                remove,
                dry_run,
            )
            .await
        }
        PrCmd::Close { number } | PrCmd::Reopen { number } => {
            if !gh.capabilities().close_reopen {
                return Err(unsupported_here("closing pull requests"));
            }
            let open = matches!(cmd, PrCmd::Reopen { .. });
            gh.set_change_request_open(*number, open)
                .await
                .map_err(gh_err)?;
            let state = if open {
                crate::forge::state::OPEN
            } else {
                crate::forge::state::CLOSED
            };
            Ok(Outcome::new(
                json!({"number": number, "state": state, "dry_run": dry_run}),
                format!("#{number} is {}", state.to_lowercase()),
            ))
        }
        PrCmd::EditComment {
            number,
            id,
            body,
            body_file,
        } => {
            edit_comment_with(
                gh,
                Item::ChangeRequest(*number),
                id,
                body,
                body_file,
                dry_run,
            )
            .await
        }
        PrCmd::SubmitReview {
            number,
            approve,
            request_changes,
            body,
            comments_file,
        } => {
            let comments = match comments_file {
                Some(f) => {
                    let text = std::fs::read_to_string(f).map_err(|e| {
                        CliError::new(
                            exit::NOT_FOUND,
                            "not_found",
                            format!("{}: {e}", f.display()),
                        )
                    })?;
                    review_comments_arg(&text)?
                }
                None => Vec::new(),
            };
            let body = body.clone().unwrap_or_default();
            let verdict = if *approve {
                Some(crate::forge::ReviewKind::Approve)
            } else if *request_changes {
                Some(crate::forge::ReviewKind::RequestChanges)
            } else {
                None
            };
            if comments.is_empty() && verdict.is_none() && body.trim().is_empty() {
                return Err(CliError::new(exit::USAGE, "usage", "the review is empty")
                    .hint("pass --comments-file, --body, --approve or --request-changes"));
            }
            let head = gh.change_request(*number).await.map_err(gh_err)?.head_sha;
            let n = comments.len();
            let review = crate::forge::NewReview {
                verdict,
                body,
                commit: head.clone(),
                comments: comments
                    .into_iter()
                    .map(|mut c| {
                        c.commit = head.clone();
                        c
                    })
                    .collect(),
            };
            gh.submit_review(*number, &review).await.map_err(gh_err)?;
            let word = match verdict {
                Some(crate::forge::ReviewKind::Approve) => "approve",
                Some(crate::forge::ReviewKind::RequestChanges) => "request_changes",
                None => "comment",
            };
            Ok(Outcome::new(
                json!({"number": number, "comments": n, "verdict": word, "dry_run": dry_run}),
                format!("sent a review of #{number} with {n} comments"),
            ))
        }
        PrCmd::Review {
            number,
            approve,
            body,
            ..
        } => {
            if !gh.capabilities().reviews {
                return Err(CliError::new(
                    exit::PRECONDITION,
                    "unsupported",
                    "this provider does not take reviews from Git-eze",
                ));
            }
            let body = body.clone().unwrap_or_default();
            let (kind, word) = if *approve {
                (crate::forge::ReviewKind::Approve, "approve")
            } else {
                (crate::forge::ReviewKind::RequestChanges, "request_changes")
            };
            if !*approve && body.trim().is_empty() {
                return Err(CliError::new(
                    exit::USAGE,
                    "usage",
                    "requesting changes needs a comment",
                )
                .hint("pass --body TEXT"));
            }
            gh.review(*number, kind, &body).await.map_err(gh_err)?;
            Ok(Outcome::new(
                json!({"number": number, "verdict": word, "dry_run": dry_run}),
                format!("reviewed #{number}: {word}"),
            ))
        }
    }
}

pub async fn run(cmd: &RunCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (gh, _, repo) = open_forge(cx).await?;
    let head = if matches!(cmd, RunCmd::List) {
        let branch = repo
            .git
            .run_async(
                ["symbolic-ref", "--short", "-q", "HEAD"],
                crate::git::Mode::Background,
            )
            .await
            .ok()
            .map(|o| String::from_utf8_lossy(&o).trim().to_string());
        let oid = repo
            .git
            .run_async(["rev-parse", "HEAD"], crate::git::Mode::Background)
            .await
            .ok()
            .map(|o| String::from_utf8_lossy(&o).trim().to_string());
        branch.zip(oid)
    } else {
        None
    };
    run_with(cmd, gh.as_ref(), head, cx.dry_run).await
}

/// CI runs through the same `Forge` calls the log pane makes.
pub(crate) async fn run_with(
    cmd: &RunCmd,
    gh: &dyn Forge,
    head: Option<(String, String)>,
    dry_run: bool,
) -> Result<Outcome, CliError> {
    let caps = gh.capabilities();
    match cmd {
        RunCmd::List => {
            let runs = match &head {
                Some((b, o)) => gh.runs(b, o).await.map_err(gh_err)?,
                None => Vec::new(),
            };
            let human = runs
                .iter()
                .map(|r| format!("{} {} [{}]", r.id, r.pipeline, state_word(r.state)))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(
                json!({"runs": runs.iter().map(|r| json!({"id": r.id, "pipeline": r.pipeline,
                    "title": r.title, "state": state_word(r.state), "url": r.url}))
                    .collect::<Vec<_>>()}),
                human,
            ))
        }
        RunCmd::View { run } => {
            if !caps.run_logs {
                return Err(unsupported_here("CI logs"));
            }
            let jobs = gh.run_jobs(*run).await.map_err(gh_err)?;
            let human = jobs
                .iter()
                .map(|j| format!("{} {} [{}]", j.id, j.name, state_word(j.state)))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(
                json!({"run": run, "jobs": jobs.iter().map(|j| json!({"id": j.id, "name": j.name,
                    "stage": j.stage, "state": state_word(j.state), "url": j.url}))
                    .collect::<Vec<_>>()}),
                human,
            ))
        }
        RunCmd::Log { run, job } => {
            if !caps.run_logs {
                return Err(unsupported_here("CI logs"));
            }
            let raw = gh.job_log(*run, *job).await.map_err(gh_err)?;
            let log = crate::forge::job_log_lines(gh.kind(), &raw);
            Ok(Outcome::new(
                json!({"run": run, "job": job, "cut": log.cut, "lines": log.lines}),
                log.lines.join("\n"),
            ))
        }
        RunCmd::Rerun { run, all } => {
            if *all {
                if !caps.rerun_all {
                    return Err(unsupported_here("running CI again"));
                }
                gh.rerun_all(*run).await.map_err(gh_err)?;
            } else {
                if !caps.check_reruns {
                    return Err(unsupported_here("re-running CI jobs"));
                }
                gh.rerun_failed(*run).await.map_err(gh_err)?;
            }
            Ok(Outcome::new(
                json!({"run": run, "all": all, "dry_run": dry_run}),
                format!("run {run} started again"),
            ))
        }
        RunCmd::Cancel { run } => {
            if !caps.cancel_runs {
                return Err(unsupported_here("stopping CI runs"));
            }
            gh.cancel_run(*run).await.map_err(gh_err)?;
            Ok(Outcome::new(
                json!({"run": run, "dry_run": dry_run}),
                format!("run {run} stopped"),
            ))
        }
    }
}

pub async fn notifications(cmd: &NotificationsCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (gh, login, _) = open_forge(cx).await?;
    notifications_with(cmd, gh.as_ref(), &login).await
}

pub(crate) async fn notifications_with(
    cmd: &NotificationsCmd,
    gh: &dyn Forge,
    login: &str,
) -> Result<Outcome, CliError> {
    let NotificationsCmd::List = cmd;
    let prs = gh.change_requests().await.map_err(gh_err)?;
    let list = crate::app::notify::needs_you(&prs, login);
    let human = list
        .iter()
        .map(|n| format!("{} #{} {}", n.kind.key(), n.number, n.title))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Outcome::new(
        json!({"login": login, "notifications": list.iter().map(|n| json!({
            "kind": n.kind.key(), "number": n.number, "title": n.title, "url": n.url}))
            .collect::<Vec<_>>()}),
        human,
    ))
}

pub async fn issue(cmd: &IssueCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (gh, login, _) = open_forge(cx).await?;
    if let IssueCmd::List { closed, mine } = cmd {
        return issue_list_with(gh.as_ref(), *closed, *mine, &login).await;
    }
    issue_with(cmd, gh.as_ref(), cx.dry_run).await
}

/// The Issues section's list with its filter (the same `filter_issues` the app uses).
pub(crate) async fn issue_list_with(
    gh: &dyn Forge,
    closed: bool,
    mine: bool,
    login: &str,
) -> Result<Outcome, CliError> {
    use crate::app::github_state::{IssueFilter, filter_issues};
    let filter = if closed {
        IssueFilter::Closed
    } else if mine {
        IssueFilter::Mine
    } else {
        IssueFilter::Open
    };
    let (open, gone) = if closed {
        (Vec::new(), gh.closed_issues().await.map_err(gh_err)?)
    } else {
        (gh.issues().await.map_err(gh_err)?, Vec::new())
    };
    let issues = filter_issues(&open, &gone, login, filter);
    let human = issues
        .iter()
        .map(|i| format!("#{} {}", i.number, i.title))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Outcome::new(
        json!({"issues": issues.iter().map(|i| issue_row(i)).collect::<Vec<_>>()}),
        human,
    ))
}

fn issue_row(i: &crate::forge::Issue) -> Value {
    json!({"number": i.number, "title": i.title, "author": i.author.login,
        "labels": i.labels.clone(),
        "assignees": i.assignees.iter().map(|a| a.login.clone()).collect::<Vec<_>>(),
        "url": i.url, "updated_at": i.updated_at})
}

/// Text from `--body` or `--body-file`; `what` names it in the error.
fn text_arg(
    body: &Option<String>,
    body_file: &Option<std::path::PathBuf>,
    what: &str,
) -> Result<String, CliError> {
    match (body, body_file) {
        (Some(b), _) => Ok(b.clone()),
        (None, Some(f)) => std::fs::read_to_string(f).map_err(|e| {
            CliError::new(
                exit::NOT_FOUND,
                "not_found",
                format!("{}: {e}", f.display()),
            )
        }),
        (None, None) => Err(
            CliError::new(exit::USAGE, "usage", format!("{what} is missing"))
                .hint("pass --body TEXT or --body-file FILE"),
        ),
    }
}

fn timeline_row(i: &crate::forge::TimelineItem) -> Value {
    let (kind, state) = match &i.kind {
        crate::forge::TimelineKind::Comment => ("comment", String::new()),
        crate::forge::TimelineKind::Review(s) => ("review", s.clone()),
    };
    json!({"id": i.id, "kind": kind, "state": state, "author": i.author.login, "body": i.body,
        "created_at": i.created_at, "edited": i.edited, "url": i.url})
}

/// The comments of `pr submit-review --comments-file`: `[{"path", "line", "start_line"?,
/// "body"}]`.
pub(crate) fn review_comments_arg(
    text: &str,
) -> Result<Vec<crate::forge::NewReviewComment>, CliError> {
    #[derive(serde::Deserialize)]
    struct Row {
        path: String,
        line: u32,
        #[serde(default)]
        start_line: Option<u32>,
        body: String,
    }
    let rows: Vec<Row> = serde_json::from_str(text).map_err(|e| {
        CliError::new(
            exit::USAGE,
            "usage",
            format!("the comments file is not valid: {e}"),
        )
    })?;
    Ok(rows
        .into_iter()
        .map(|r| crate::forge::NewReviewComment {
            path: r.path,
            start_line: r.start_line.unwrap_or(r.line),
            line: r.line,
            body: r.body,
            commit: String::new(),
        })
        .collect())
}

use crate::forge::Item;

/// Which list `change_with` edits.
#[derive(Clone, Copy)]
enum Edits {
    Labels,
    Assignees,
    Reviewers,
}

fn unsupported_here(what: &str) -> CliError {
    CliError::new(
        exit::PRECONDITION,
        "unsupported",
        format!("this provider does not offer {what} from Git-eze"),
    )
}

/// Labels, assignees or reviewers: the same `Forge` calls the pickers make.
async fn change_with(
    gh: &dyn Forge,
    on: Item,
    what: Edits,
    add: &[String],
    remove: &[String],
    dry_run: bool,
) -> Result<Outcome, CliError> {
    let caps = gh.capabilities();
    let (allowed, name) = match what {
        Edits::Labels => (caps.labels, "labels"),
        Edits::Assignees => (caps.assignees, "assignees"),
        Edits::Reviewers => (caps.reviewer_requests, "review requests"),
    };
    if !allowed {
        return Err(unsupported_here(name));
    }
    let c = crate::forge::Change {
        add: add.to_vec(),
        remove: remove.to_vec(),
    };
    if c.is_empty() {
        return Err(CliError::new(exit::USAGE, "usage", "nothing to change")
            .hint("pass --add NAME or --remove NAME"));
    }
    match what {
        Edits::Labels => gh.set_labels(on, &c).await,
        Edits::Assignees => gh.set_assignees(on, &c).await,
        Edits::Reviewers => gh.request_reviewers(on.number(), &c).await,
    }
    .map_err(gh_err)?;
    let n = on.number();
    Ok(Outcome::new(
        json!({"number": n, "add": c.add, "remove": c.remove, "dry_run": dry_run}),
        format!("changed the {name} of #{n}"),
    ))
}

async fn edit_comment_with(
    gh: &dyn Forge,
    on: Item,
    id: &str,
    body: &Option<String>,
    body_file: &Option<std::path::PathBuf>,
    dry_run: bool,
) -> Result<Outcome, CliError> {
    if !gh.capabilities().edit_comments {
        return Err(unsupported_here("editing comments"));
    }
    let text = text_arg(body, body_file, "the comment's text")?;
    gh.edit_comment(on, id, &text).await.map_err(gh_err)?;
    let n = on.number();
    Ok(Outcome::new(
        json!({"number": n, "id": id, "dry_run": dry_run}),
        format!("edited comment {id} on #{n}"),
    ))
}

/// Refused in plain terms when the provider does not open issues in Git-eze.
fn needs_issue_view(gh: &dyn Forge) -> Result<(), CliError> {
    if gh.capabilities().issue_view {
        Ok(())
    } else {
        Err(CliError::new(
            exit::PRECONDITION,
            "unsupported",
            "this provider does not offer issue changes from Git-eze",
        ))
    }
}

pub(crate) async fn issue_with(
    cmd: &IssueCmd,
    gh: &dyn Forge,
    dry_run: bool,
) -> Result<Outcome, CliError> {
    let row = issue_row;
    match cmd {
        IssueCmd::List { closed, mine } => issue_list_with(gh, *closed, *mine, "").await,
        IssueCmd::View { number } if gh.capabilities().issue_view => {
            let i = gh.issue(*number).await.map_err(gh_err)?;
            let mut human = format!(
                "#{} {} [{}]\n{}\n\n{}",
                i.number, i.title, i.state, i.url, i.body
            );
            for c in &i.comments {
                human.push_str(&format!("\n\n{}: {}", c.author.login, c.body));
            }
            Ok(Outcome::new(
                json!({"number": i.number, "title": i.title, "author": i.author.login,
                    "labels": i.labels, "url": i.url, "updated_at": i.created_at,
                    "body": i.body, "state": i.state,
                    "assignees": i.assignees.iter().map(|a| a.login.clone()).collect::<Vec<_>>(),
                    "comments": i.comments.iter().map(timeline_row).collect::<Vec<_>>()}),
                human,
            ))
        }
        IssueCmd::View { number } => {
            let issues = gh.issues().await.map_err(gh_err)?;
            let i = issues.iter().find(|i| i.number == *number).ok_or_else(|| {
                CliError::new(
                    exit::NOT_FOUND,
                    "not_found",
                    format!("#{number} is not an open issue"),
                )
            })?;
            Ok(Outcome::new(
                row(i),
                format!("#{} {}\n{}", i.number, i.title, i.url),
            ))
        }
        IssueCmd::Comment {
            number,
            body,
            body_file,
        } => {
            needs_issue_view(gh)?;
            let text = text_arg(body, body_file, "the comment's text")?;
            gh.issue_comment(*number, &text).await.map_err(gh_err)?;
            Ok(Outcome::new(
                json!({"number": number, "dry_run": dry_run}),
                format!("commented on #{number}"),
            ))
        }
        IssueCmd::Labels {
            number,
            add,
            remove,
        } => {
            change_with(
                gh,
                Item::Issue(*number),
                Edits::Labels,
                add,
                remove,
                dry_run,
            )
            .await
        }
        IssueCmd::Assign {
            number,
            add,
            remove,
        } => {
            change_with(
                gh,
                Item::Issue(*number),
                Edits::Assignees,
                add,
                remove,
                dry_run,
            )
            .await
        }
        IssueCmd::EditComment {
            number,
            id,
            body,
            body_file,
        } => edit_comment_with(gh, Item::Issue(*number), id, body, body_file, dry_run).await,
        IssueCmd::Close { number } | IssueCmd::Reopen { number } => {
            needs_issue_view(gh)?;
            let open = matches!(cmd, IssueCmd::Reopen { .. });
            gh.set_issue_state(*number, open).await.map_err(gh_err)?;
            let state = if open {
                crate::forge::state::OPEN
            } else {
                crate::forge::state::CLOSED
            };
            Ok(Outcome::new(
                json!({"number": number, "state": state, "dry_run": dry_run}),
                format!("#{number} is {}", state.to_lowercase()),
            ))
        }
        IssueCmd::Create {
            title,
            body,
            body_file,
        } => {
            needs_issue_view(gh)?;
            if title.trim().is_empty() {
                return Err(CliError::new(exit::USAGE, "usage", "the title is empty"));
            }
            let body = if body.is_none() && body_file.is_none() {
                String::new()
            } else {
                text_arg(body, body_file, "the description")?
            };
            let url = gh
                .create_issue(&crate::forge::NewIssue {
                    title: title.clone(),
                    body,
                })
                .await
                .map_err(gh_err)?;
            Ok(Outcome::new(json!({"url": url, "dry_run": dry_run}), url))
        }
    }
}

/// Accounts: the same list and saved choice the top bar's switcher uses (D15). Logins and gh
/// config folders only; nothing reads a token.
pub async fn account(cmd: &AccountCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (file, mut settings) = cx.settings()?;
    let program = settings.gh();
    let data = crate::app::settings::data_dir();
    let accounts = github::accounts::list(&program, &cx.log, data.as_deref()).await;
    let row = |a: &github::accounts::Account| json!({"login": a.login, "own_config": a.config_dir.is_none()});
    match cmd {
        AccountCmd::List => {
            let human = accounts
                .iter()
                .map(|a| a.login.clone())
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(
                json!({"accounts": accounts.iter().map(row).collect::<Vec<_>>()}),
                human,
            ))
        }
        AccountCmd::Get => {
            let repo = cx.repo(&settings).await?;
            let chosen = settings.repo(&repo.root).gh_account;
            let shown = github::accounts::shown_account(&accounts, chosen.as_ref());
            let mut data = shown.as_ref().map(row).unwrap_or(json!({"login": null}));
            data["chosen"] = json!(chosen.is_some());
            let human = shown
                .map(|a| a.login)
                .unwrap_or_else(|| "(signed out)".into());
            Ok(Outcome::new(data, human))
        }
        AccountCmd::Use { login } => {
            let repo = cx.repo(&settings).await?;
            let a = accounts
                .iter()
                .find(|a| a.login.eq_ignore_ascii_case(login))
                .ok_or_else(|| {
                    CliError::new(
                        exit::NOT_FOUND,
                        "not_found",
                        format!("gh is not signed in as {login}"),
                    )
                    .hint("`git-eze-cli account list` names the signed-in accounts")
                })?;
            let want = crate::app::settings::GhAccount {
                login: a.login.clone(),
                config_dir: a.config_dir.clone(),
            };
            let changed = settings.repo(&repo.root).gh_account.as_ref() != Some(&want);
            if changed && !cx.dry_run {
                settings.update_repo(&repo.root, |p| p.gh_account = Some(want));
                settings.save_to(&file).map_err(|e| {
                    CliError::new(
                        exit::PRECONDITION,
                        "save_failed",
                        format!("could not save {}: {e}", file.display()),
                    )
                })?;
            }
            Ok(Outcome::new(
                json!({"login": a.login, "changed": changed, "dry_run": cx.dry_run}),
                format!("{} uses {}", repo.root.display(), a.login),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comments_file_reads_lines_and_ranges() {
        let c = review_comments_arg(
            r#"[{"path":"a.rs","line":5,"start_line":3,"body":"x"},{"path":"b","line":2,"body":"y"}]"#,
        )
        .unwrap();
        assert_eq!((c[0].start_line, c[0].line), (3, 5));
        assert_eq!((c[1].start_line, c[1].line), (2, 2));
        assert!(review_comments_arg("{").is_err());
    }
    use crate::forge::github::Gh;
    use crate::forge::github::fake::FakeGh;
    use crate::git::CommandLog;
    use crate::git::Wait as _;

    const PRS: &str = include_str!("../../forge/github/fixtures/pr_list.json");
    const ISSUES: &str = include_str!("../../forge/github/fixtures/issue_list.json");
    const CHECKS: &str = include_str!("../../forge/github/fixtures/pr_checks.json");
    const VIEW: &str = include_str!("../../forge/github/fixtures/pr_view.json");

    fn gh(f: &FakeGh) -> Gh {
        Gh::new(&f.program, f.dir.path(), CommandLog::default(), "o/r")
    }

    #[test]
    fn labels_people_closing_and_comment_edits_go_through_forge() {
        let f = FakeGh::new();
        let g = gh(&f);
        let labels = PrCmd::Labels {
            number: 4,
            add: vec!["bug".into()],
            remove: vec![],
        };
        let out = pr_with(&labels, &g, "me", None, false).wait().unwrap();
        assert_eq!(out.data["add"][0], "bug");
        let empty = IssueCmd::Assign {
            number: 4,
            add: vec![],
            remove: vec![],
        };
        assert!(
            issue_with(&empty, &g, false).wait().is_err(),
            "nothing to change"
        );
        let close = PrCmd::Close { number: 4 };
        let out = pr_with(&close, &g, "me", None, false).wait().unwrap();
        assert_eq!(out.data["state"], "CLOSED");
        let edit = IssueCmd::EditComment {
            number: 4,
            id: "99".into(),
            body: Some("better".into()),
            body_file: None,
        };
        issue_with(&edit, &g, false).wait().unwrap();
        let bad = PrCmd::EditComment {
            number: 4,
            id: "IC_node".into(),
            body: Some("x".into()),
            body_file: None,
        };
        assert!(pr_with(&bad, &g, "me", None, false).wait().is_err());
    }

    #[test]
    fn run_jobs_logs_rerun_and_cancel_go_through_forge() {
        let f = FakeGh::new();
        f.answer(
            "run-view",
            include_str!("../../forge/github/fixtures/run_jobs.json"),
        );
        let g = gh(&f);
        let out = run_with(&RunCmd::View { run: 9 }, &g, None, false)
            .wait()
            .unwrap();
        assert_eq!(out.data["jobs"][1]["state"], "fail");
        run_with(&RunCmd::Rerun { run: 9, all: true }, &g, None, false)
            .wait()
            .unwrap();
        run_with(&RunCmd::Cancel { run: 9 }, &g, None, false)
            .wait()
            .unwrap();
        let none = run_with(&RunCmd::List, &g, None, false).wait().unwrap();
        assert_eq!(none.data["runs"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn pr_list_view_and_checks_go_through_the_fake_gh() {
        let f = FakeGh::new();
        f.answer("pr-list", PRS);
        f.answer("pr-view", VIEW);
        f.answer("pr-checks", CHECKS);
        let g = gh(&f);
        let all = PrCmd::List {
            assigned: false,
            review_requested: false,
            all: true,
        };
        let out = pr_with(&all, &g, "someone", None, false).wait().unwrap();
        let n = out.data["pull_requests"].as_array().unwrap().len();
        assert!(n > 0, "{}", out.data);
        let mine = PrCmd::List {
            assigned: true,
            review_requested: false,
            all: false,
        };
        let out = pr_with(&mine, &g, "nobody-at-all", None, false)
            .wait()
            .unwrap();
        assert_eq!(out.data["pull_requests"].as_array().unwrap().len(), 0);
        let out = pr_with(&PrCmd::View { number: 1 }, &g, "x", None, false)
            .wait()
            .unwrap();
        assert!(out.data["title"].is_string());
        let out = pr_with(&PrCmd::Checks { number: 1 }, &g, "x", None, false)
            .wait()
            .unwrap();
        assert!(out.data["checks"].is_array());
        let calls = f.calls();
        assert!(
            calls
                .iter()
                .all(|c| c.contains("-R o/r") || c.contains("o/r")),
            "{calls:?}"
        );
    }

    #[test]
    fn issues_list_view_comment_close_and_create() {
        let f = FakeGh::new();
        f.answer("issue-list", ISSUES);
        f.answer(
            "issue-view",
            include_str!("../../forge/github/fixtures/issue_view.json"),
        );
        let g = gh(&f);
        let out = issue_with(
            &IssueCmd::List {
                closed: false,
                mine: false,
            },
            &g,
            false,
        )
        .wait()
        .unwrap();
        assert!(out.data["issues"][0]["number"].as_u64().is_some());
        let one = issue_with(&IssueCmd::View { number: 12 }, &g, false)
            .wait()
            .unwrap();
        assert_eq!(one.data["number"], 12);
        assert_eq!(one.data["state"], "OPEN");
        assert_eq!(one.data["assignees"][0], "ann");
        assert_eq!(one.data["comments"][0]["kind"], "comment");
        let comment = IssueCmd::Comment {
            number: 12,
            body: Some("Thanks".into()),
            body_file: None,
        };
        issue_with(&comment, &g, false).wait().unwrap();
        let closed = issue_with(&IssueCmd::Close { number: 12 }, &g, false)
            .wait()
            .unwrap();
        assert_eq!(closed.data["state"], "CLOSED");
        let empty = IssueCmd::Comment {
            number: 12,
            body: None,
            body_file: None,
        };
        let e = issue_with(&empty, &g, false).wait().err().unwrap();
        assert_eq!(e.exit, exit::USAGE);
        let create = IssueCmd::Create {
            title: "New".into(),
            body: None,
            body_file: None,
        };
        issue_with(&create, &g, false).wait().unwrap();
        let calls = f.calls();
        assert!(calls.iter().any(|c| c.starts_with("issue close 12")));
        assert!(
            calls
                .iter()
                .any(|c| c.starts_with("issue create -R o/r --title New"))
        );
    }

    #[test]
    fn a_provider_without_the_issue_view_refuses_issue_changes_and_lists_for_view() {
        use crate::forge::Capabilities;
        use crate::forge::fake::FakeForge;
        let f = FakeForge::new(Capabilities {
            issue_view: false,
            ..Capabilities::ALL
        });
        let e = issue_with(&IssueCmd::Close { number: 1 }, &f, false)
            .wait()
            .err()
            .unwrap();
        assert_eq!(e.exit, exit::PRECONDITION);
        let e = issue_with(&IssueCmd::View { number: 999_999 }, &f, false)
            .wait()
            .err()
            .unwrap();
        assert_eq!(e.exit, exit::NOT_FOUND);
    }

    #[test]
    fn line_comments_suggestions_and_reviews_go_through_forge() {
        use crate::forge::fake::FakeForge;
        use crate::forge::{Capabilities, ChangeRequestDetail, ReviewComment};
        let mut f = FakeForge::new(Capabilities::ALL);
        f.details.push(ChangeRequestDetail {
            number: 3,
            head_sha: "abc".into(),
            ..Default::default()
        });
        f.review_comments.push(ReviewComment {
            id: 1,
            path: "a.rs".into(),
            line: Some(2),
            body: "```suggestion\nx\n```".into(),
            ..Default::default()
        });
        let out = pr_with(&PrCmd::Comments { number: 3 }, &f, "me", None, false)
            .wait()
            .unwrap();
        assert_eq!(out.data["comments"][0]["suggestion"], "x");
        let line = PrCmd::Comment {
            number: 3,
            body: Some("y".into()),
            body_file: None,
            path: Some("a.rs".into()),
            line: Some(4),
            start_line: None,
            suggest: true,
        };
        let out = pr_with(&line, &f, "me", None, false).wait().unwrap();
        assert_eq!(out.data["start_line"], 4);
        let approve = PrCmd::Review {
            number: 3,
            approve: true,
            request_changes: false,
            body: None,
        };
        pr_with(&approve, &f, "me", None, false).wait().unwrap();
        let changes = PrCmd::Review {
            number: 3,
            approve: false,
            request_changes: true,
            body: None,
        };
        let e = pr_with(&changes, &f, "me", None, false)
            .wait()
            .err()
            .unwrap();
        assert_eq!(e.exit, exit::USAGE);
        assert!(f.calls().contains(&"line_comment 3 a.rs:4".to_string()));
        assert!(f.calls().contains(&"review 3".to_string()));
        // A provider without line comments says so plainly.
        let none = FakeForge::new(Capabilities {
            inline_comments: false,
            ..Capabilities::ALL
        });
        let e = pr_with(&line, &none, "me", None, false)
            .wait()
            .err()
            .unwrap();
        assert_eq!(e.exit, exit::PRECONDITION);
        // Answering a thread: found by id, refused without the capability.
        let reply = |id| PrCmd::Reply {
            number: 3,
            id,
            body: Some("ok".into()),
            body_file: None,
        };
        pr_with(&reply(1), &f, "me", None, false).wait().unwrap();
        assert!(f.calls().contains(&"reply 3 1".to_string()));
        let e = pr_with(&reply(9), &f, "me", None, false)
            .wait()
            .err()
            .unwrap();
        assert_eq!(e.exit, exit::NOT_FOUND);
        let no_replies = FakeForge::new(Capabilities {
            review_replies: false,
            ..Capabilities::ALL
        });
        let e = pr_with(&reply(1), &no_replies, "me", None, false)
            .wait()
            .err()
            .unwrap();
        assert_eq!(e.exit, exit::PRECONDITION);
    }

    #[test]
    fn notifications_list_what_needs_you() {
        use crate::forge::fake::FakeForge;
        use crate::forge::{Capabilities, ChangeRequest, CheckState, ForgeUser};
        let mut f = FakeForge::new(Capabilities::ALL);
        f.change_requests.push(ChangeRequest {
            number: 8,
            author: ForgeUser::new("me"),
            checks_state: CheckState::Fail,
            ..Default::default()
        });
        let out = notifications_with(&NotificationsCmd::List, &f, "me")
            .wait()
            .unwrap();
        assert_eq!(out.data["notifications"][0]["kind"], "check_failed");
    }

    #[test]
    fn a_dry_run_checkout_runs_nothing() {
        let f = FakeGh::new();
        let mut g = gh(&f);
        g.runner.dry_run = true;
        pr_with(&PrCmd::Checkout { number: 7 }, &g, "x", None, true)
            .wait()
            .unwrap();
        assert!(f.calls().is_empty());
        assert_eq!(g.runner.log.snapshot().len(), 1);
    }

    #[test]
    fn pr_and_issue_commands_work_against_gitlab_through_forge() {
        use crate::forge::gitlab::{Gl, fake::FakeGlab};
        let f = FakeGlab::new();
        f.answer(
            "mr-list",
            include_str!("../../forge/gitlab/fixtures/mr_list.json"),
        );
        f.answer(
            "issue-list",
            include_str!("../../forge/gitlab/fixtures/issue_list.json"),
        );
        let g = Gl::new(
            &f.program,
            f.dir.path(),
            CommandLog::default(),
            None,
            "g/p",
            None,
        );
        let all = PrCmd::List {
            assigned: false,
            review_requested: false,
            all: true,
        };
        let out = pr_with(&all, &g, "me-reviewer", None, false)
            .wait()
            .unwrap();
        assert_eq!(out.data["pull_requests"].as_array().unwrap().len(), 2);
        let out = issue_with(
            &IssueCmd::List {
                closed: false,
                mine: false,
            },
            &g,
            false,
        )
        .wait()
        .unwrap();
        assert_eq!(out.data["issues"][0]["number"], 3);
        assert!(f.calls().iter().all(|c| c.contains("g/p")));
    }
}
