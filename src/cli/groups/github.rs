//! Pull requests and issues, through the user's `gh` with the account the app uses for the
//! repository (`github::accounts::shown_account`, D15): the same `github::Gh` calls the app makes.
//! Nothing reads or stores a token.

use serde_json::{Value, json};

use crate::app::github_state::{PrFilter, filter_prs};
use crate::cli::args::{AccountCmd, IssueCmd, PrCmd};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::forge::github::{self, Availability, Gh};
use crate::forge::{ChangeRequest as PullRequest, CheckState, Forge};

fn state_word(s: CheckState) -> &'static str {
    match s {
        CheckState::None => "none",
        CheckState::Neutral => "neutral",
        CheckState::Pass => "pass",
        CheckState::Pending => "pending",
        CheckState::Fail => "fail",
    }
}

/// The repository's `gh`, and who it is signed in as; refused in plain terms when origin is not
/// on GitHub, gh is missing or nobody is signed in.
fn open_gh(cx: &Context) -> Result<(Gh, String, crate::git::repo::Repo), CliError> {
    let (settings, repo) = cx.open()?;
    let forge = repo.origin_forge(&settings.forge_hosts);
    let name = (forge.kind == crate::forge::ForgeKind::GitHub)
        .then_some(forge.repo)
        .ok_or_else(|| {
            CliError::new(
                exit::PRECONDITION,
                "not_github",
                "origin is not a GitHub repository",
            )
        })?;
    let program = settings.gh();
    let chosen = settings.repo(&repo.root).gh_account;
    let data = crate::app::settings::data_dir();
    let accounts = github::accounts::list(&program, &cx.log, data.as_deref());
    let config_dir = match github::accounts::shown_account(&accounts, chosen.as_ref()) {
        Some(a) => a.config_dir,
        None => github::accounts::config_dir_for(&settings.repo(&repo.root)),
    };
    let login = match github::availability_in(
        &program,
        &repo.root,
        cx.log.clone(),
        Some(&name),
        config_dir.as_deref(),
    ) {
        Availability::Ready { login } => login,
        Availability::Missing => {
            return Err(
                CliError::new(exit::TOOL_MISSING, "tool_missing", "gh is not installed")
                    .hint("install GitHub CLI (https://cli.github.com)"),
            );
        }
        _ => {
            return Err(CliError::new(
                exit::PRECONDITION,
                "signed_out",
                "gh is not signed in to github.com",
            )
            .hint("run `gh auth login` in a terminal"));
        }
    };
    let mut gh =
        Gh::new(&program, &repo.root, cx.log.clone(), &name).with_config_dir(config_dir.as_deref());
    gh.runner.dry_run = cx.dry_run;
    Ok((gh, login, repo))
}

pub fn pr(cmd: &PrCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (gh, login, repo) = open_gh(cx)?;
    let head = repo
        .git
        .run(
            ["symbolic-ref", "--short", "-q", "HEAD"],
            crate::git::Mode::Background,
        )
        .ok()
        .map(|o| String::from_utf8_lossy(&o).trim().to_string())
        .filter(|h| !h.is_empty());
    pr_with(cmd, &gh, &login, head.as_deref(), cx.dry_run)
}

fn pr_row(p: &PullRequest) -> Value {
    json!({"number": p.number, "title": p.title, "author": p.author.login, "draft": p.is_draft,
        "review": p.review_decision, "checks": state_word(p.checks()), "head": p.head_ref_name,
        "base": p.base_ref_name, "url": p.url, "updated_at": p.updated_at})
}

fn gh_err(e: crate::git::GitError) -> CliError {
    CliError::git(e)
}

/// The pull request commands against a ready `gh` (tests drive this with the fake gh).
pub(crate) fn pr_with(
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
            let prs = gh.change_requests().map_err(gh_err)?;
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
            let d = gh.change_request(*number).map_err(gh_err)?;
            let human = format!(
                "#{} {}\n{} -> {} ({})\n{}\n\n{}",
                d.number, d.title, d.head_ref_name, d.base_ref_name, d.state, d.url, d.body
            );
            Ok(Outcome::new(
                json!({"number": d.number, "title": d.title, "body": d.body,
                    "author": d.author.login, "state": d.state, "draft": d.is_draft,
                    "review": d.review_decision, "head": d.head_ref_name, "base": d.base_ref_name,
                    "mergeable": d.mergeable, "url": d.url,
                    "labels": d.labels.iter().map(|l| l.name.clone()).collect::<Vec<_>>(),
                    "reviews": d.latest_reviews.iter().map(|r| json!({"author": r.author.login, "state": r.state})).collect::<Vec<_>>(),
                    "commits": d.commits.iter().map(|c| json!({"id": c.oid, "subject": c.message_headline})).collect::<Vec<_>>(),
                    "files": d.files.iter().map(|f| json!({"path": f.path, "additions": f.additions, "deletions": f.deletions})).collect::<Vec<_>>()}),
                human,
            ))
        }
        PrCmd::Checkout { number } => {
            gh.checkout(*number).map_err(gh_err)?;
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
                None => gh.default_branch().map_err(gh_err)?,
            };
            let new = crate::forge::NewChangeRequest {
                head: head.clone(),
                base: base.clone(),
                title: title.clone(),
                body,
                draft: *draft,
                ..Default::default()
            };
            let url = gh.create_change_request(&new).map_err(gh_err)?;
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
            let checks = gh.checks(*number).map_err(gh_err)?;
            let state = crate::forge::rollup(checks.iter().map(|c| c.check_state()));
            let human = checks
                .iter()
                .map(|c| format!("{} {}", state_word(c.check_state()), c.name))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(
                json!({"number": number, "state": state_word(state),
                    "checks": checks.iter().map(|c| json!({"name": c.name, "workflow": c.workflow,
                        "state": state_word(c.check_state()), "link": c.link})).collect::<Vec<_>>()}),
                human,
            ))
        }
    }
}

pub fn issue(cmd: &IssueCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (gh, _, _) = open_gh(cx)?;
    issue_with(cmd, &gh)
}

pub(crate) fn issue_with(cmd: &IssueCmd, gh: &dyn Forge) -> Result<Outcome, CliError> {
    let issues = gh.issues().map_err(gh_err)?;
    let row = |i: &crate::forge::Issue| {
        json!({"number": i.number, "title": i.title, "author": i.author.login,
            "labels": i.labels.iter().map(|l| l.name.clone()).collect::<Vec<_>>(),
            "url": i.url, "updated_at": i.updated_at})
    };
    match cmd {
        IssueCmd::List => {
            let human = issues
                .iter()
                .map(|i| format!("#{} {}", i.number, i.title))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::new(
                json!({"issues": issues.iter().map(row).collect::<Vec<_>>()}),
                human,
            ))
        }
        IssueCmd::View { number } => {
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
    }
}

/// Accounts: the same list and saved choice the top bar's switcher uses (D15). Logins and gh
/// config folders only; nothing reads a token.
pub fn account(cmd: &AccountCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (file, mut settings) = cx.settings()?;
    let program = settings.gh();
    let data = crate::app::settings::data_dir();
    let accounts = github::accounts::list(&program, &cx.log, data.as_deref());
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
            let repo = cx.repo(&settings)?;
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
            let repo = cx.repo(&settings)?;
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
    use crate::forge::github::fake::FakeGh;
    use crate::git::CommandLog;

    const PRS: &str = include_str!("../../forge/github/fixtures/pr_list.json");
    const ISSUES: &str = include_str!("../../forge/github/fixtures/issue_list.json");
    const CHECKS: &str = include_str!("../../forge/github/fixtures/pr_checks.json");
    const VIEW: &str = include_str!("../../forge/github/fixtures/pr_view.json");

    fn gh(f: &FakeGh) -> Gh {
        Gh::new(&f.program, f.dir.path(), CommandLog::default(), "o/r")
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
        let out = pr_with(&all, &g, "someone", None, false).unwrap();
        let n = out.data["pull_requests"].as_array().unwrap().len();
        assert!(n > 0, "{}", out.data);
        let mine = PrCmd::List {
            assigned: true,
            review_requested: false,
            all: false,
        };
        let out = pr_with(&mine, &g, "nobody-at-all", None, false).unwrap();
        assert_eq!(out.data["pull_requests"].as_array().unwrap().len(), 0);
        let out = pr_with(&PrCmd::View { number: 1 }, &g, "x", None, false).unwrap();
        assert!(out.data["title"].is_string());
        let out = pr_with(&PrCmd::Checks { number: 1 }, &g, "x", None, false).unwrap();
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
    fn issues_list_and_view_one_and_a_missing_one_is_not_found() {
        let f = FakeGh::new();
        f.answer("issue-list", ISSUES);
        let g = gh(&f);
        let out = issue_with(&IssueCmd::List, &g).unwrap();
        let first = out.data["issues"][0]["number"].as_u64().unwrap();
        let one = issue_with(&IssueCmd::View { number: first }, &g).unwrap();
        assert_eq!(one.data["number"], first);
        let e = issue_with(&IssueCmd::View { number: 999_999 }, &g)
            .err()
            .unwrap();
        assert_eq!(e.exit, exit::NOT_FOUND);
    }

    #[test]
    fn a_dry_run_checkout_runs_nothing() {
        let f = FakeGh::new();
        let mut g = gh(&f);
        g.runner.dry_run = true;
        pr_with(&PrCmd::Checkout { number: 7 }, &g, "x", None, true).unwrap();
        assert!(f.calls().is_empty());
        assert_eq!(g.runner.log.snapshot().len(), 1);
    }
}
