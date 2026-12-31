//! Argument vectors for every `gh` command the app runs. Pure, so each is tested as a vector. Every
//! command names the repository with `-R owner/repo`, so gh never asks which remote to use.

use std::path::Path;

pub const PR_LIST_FIELDS: &str = "number,title,author,assignees,state,isDraft,reviewDecision,reviewRequests,statusCheckRollup,headRefName,headRefOid,headRepositoryOwner,baseRefName,isCrossRepository,url,updatedAt";
pub const PR_VIEW_FIELDS: &str = "number,title,body,author,assignees,state,isDraft,reviewDecision,reviewRequests,latestReviews,labels,commits,files,headRefName,headRefOid,baseRefName,baseRefOid,isCrossRepository,mergeable,url";
pub const PR_CHECKS_FIELDS: &str = "name,workflow,bucket,state,link,description";
pub const RUN_LIST_FIELDS: &str =
    "databaseId,workflowName,displayTitle,status,conclusion,headBranch,headSha,url,attempt";
pub const PR_TIMELINE_FIELDS: &str = "comments,reviews";
pub const ISSUE_VIEW_FIELDS: &str =
    "number,title,body,author,state,labels,assignees,createdAt,comments,url";
pub const ISSUE_LIST_FIELDS: &str = "number,title,author,labels,assignees,url,updatedAt";
pub const RELEASE_LIST_FIELDS: &str = "tagName,name,isDraft,isPrerelease,publishedAt";

/// How many open pull requests and issues are listed.
pub const LIST_LIMIT: &str = "100";

fn v(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

pub fn auth_status() -> Vec<String> {
    v(&[
        "auth",
        "status",
        "--hostname",
        "github.com",
        "--json",
        "hosts",
    ])
}

pub fn default_branch(repo: &str) -> Vec<String> {
    v(&["repo", "view", repo, "--json", "defaultBranchRef"])
}

pub fn pr_list(repo: &str) -> Vec<String> {
    v(&[
        "pr",
        "list",
        "-R",
        repo,
        "--state",
        "open",
        "--limit",
        LIST_LIMIT,
        "--json",
        PR_LIST_FIELDS,
    ])
}

/// The newest merged pull requests from `branch` (a few, as a fork's branch can share its name).
pub fn pr_merged_from(repo: &str, branch: &str) -> Vec<String> {
    v(&[
        "pr",
        "list",
        "-R",
        repo,
        "--state",
        "merged",
        &format!("--head={branch}"),
        "--limit",
        "5",
        "--json",
        PR_LIST_FIELDS,
    ])
}

/// How many commits `base` has that the commit `head` does not, as a bare number.
pub fn behind(repo: &str, base: &str, head: &str) -> Vec<String> {
    // The branch is one part of the address: its slashes and marks are written as codes.
    let base: String = base
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect();
    v(&[
        "api",
        &format!("repos/{repo}/compare/{base}...{head}?per_page=1"),
        "--jq",
        ".behind_by",
    ])
}

pub fn pr_update_branch(repo: &str, number: u64) -> Vec<String> {
    v(&["pr", "update-branch", &number.to_string(), "-R", repo])
}

pub fn pr_view(repo: &str, number: u64) -> Vec<String> {
    v(&[
        "pr",
        "view",
        &number.to_string(),
        "-R",
        repo,
        "--json",
        PR_VIEW_FIELDS,
    ])
}

pub fn pr_checks(repo: &str, number: u64) -> Vec<String> {
    v(&[
        "pr",
        "checks",
        &number.to_string(),
        "-R",
        repo,
        "--json",
        PR_CHECKS_FIELDS,
    ])
}

pub fn run_list(repo: &str, branch: &str) -> Vec<String> {
    v(&[
        "run",
        "list",
        "-R",
        repo,
        "--branch",
        branch,
        "--limit",
        "20",
        "--json",
        RUN_LIST_FIELDS,
    ])
}

/// The GraphQL query for open issues' parents (sub-issues); `gh issue list --json` has no
/// parent field.
const ISSUE_PARENTS_QUERY: &str = "query($owner:String!,$name:String!){repository(owner:$owner,name:$name){issues(first:100,states:OPEN,orderBy:{field:UPDATED_AT,direction:DESC}){nodes{number parent{number}}}}}";

/// `gh api graphql` for each open issue's parent; `repo` is `owner/name`.
pub fn issue_parents(repo: &str) -> Vec<String> {
    let (owner, name) = repo.split_once('/').unwrap_or((repo, ""));
    v(&[
        "api",
        "graphql",
        "-f",
        &format!("query={ISSUE_PARENTS_QUERY}"),
        "-F",
        &format!("owner={owner}"),
        "-F",
        &format!("name={name}"),
    ])
}

/// Forks `repo` (`owner/name`) to the signed-in account. The API and not `gh repo fork`, which
/// renames the user's `origin` and prints words, not data.
pub fn fork(repo: &str) -> Vec<String> {
    v(&["api", "--method", "POST", &format!("repos/{repo}/forks")])
}

pub fn issue_list(repo: &str) -> Vec<String> {
    issue_list_in(repo, "open")
}

/// `gh issue list` in one state (`open` or `closed`).
pub fn issue_list_in(repo: &str, state: &str) -> Vec<String> {
    v(&[
        "issue",
        "list",
        "-R",
        repo,
        "--state",
        state,
        "--limit",
        LIST_LIMIT,
        "--json",
        ISSUE_LIST_FIELDS,
    ])
}

/// A pull request's comments and reviews (its conversation).
pub fn pr_timeline(repo: &str, number: u64) -> Vec<String> {
    v(&[
        "pr",
        "view",
        &number.to_string(),
        "-R",
        repo,
        "--json",
        PR_TIMELINE_FIELDS,
    ])
}

pub fn issue_view(repo: &str, number: u64) -> Vec<String> {
    v(&[
        "issue",
        "view",
        &number.to_string(),
        "-R",
        repo,
        "--json",
        ISSUE_VIEW_FIELDS,
    ])
}

pub fn issue_comment(repo: &str, number: u64, body_file: &Path) -> Vec<String> {
    let mut a = v(&["issue", "comment", &number.to_string(), "-R", repo]);
    a.push("--body-file".into());
    a.push(body_file.to_string_lossy().into_owned());
    a
}

/// `gh issue close` or `gh issue reopen`.
pub fn issue_state(repo: &str, number: u64, open: bool) -> Vec<String> {
    let verb = if open { "reopen" } else { "close" };
    v(&["issue", verb, &number.to_string(), "-R", repo])
}

pub fn issue_create(repo: &str, title: &str, body_file: &Path) -> Vec<String> {
    let mut a = v(&["issue", "create", "-R", repo, "--title", title]);
    a.push("--body-file".into());
    a.push(body_file.to_string_lossy().into_owned());
    a
}

pub fn release_list(repo: &str) -> Vec<String> {
    v(&[
        "release",
        "list",
        "-R",
        repo,
        "--limit",
        LIST_LIMIT,
        "--json",
        RELEASE_LIST_FIELDS,
    ])
}

pub use crate::forge::types::{MergeMethod, NewChangeRequest as NewPr, ReviewKind};

pub fn pr_create(repo: &str, pr: &NewPr, body_file: &Path) -> Vec<String> {
    let mut a = v(&[
        "pr", "create", "-R", repo, "--head", &pr.head, "--base", &pr.base, "--title", &pr.title,
    ]);
    a.push("--body-file".into());
    a.push(body_file.to_string_lossy().into_owned());
    if pr.draft {
        a.push("--draft".into());
    }
    for r in &pr.reviewers {
        a.push("--reviewer".into());
        a.push(r.clone());
    }
    for l in &pr.labels {
        a.push("--label".into());
        a.push(l.clone());
    }
    for p in &pr.assignees {
        a.push("--assignee".into());
        a.push(p.clone());
    }
    a
}

/// `gh pr checkout` runs in the repo, so it uses the local remotes (a fork's branch is fetched
/// from the fork).
pub fn pr_checkout(repo: &str, number: u64) -> Vec<String> {
    v(&["pr", "checkout", &number.to_string(), "-R", repo])
}

pub fn pr_merge(repo: &str, number: u64, method: MergeMethod, delete_branch: bool) -> Vec<String> {
    let mut a = v(&["pr", "merge", &number.to_string(), "-R", repo]);
    a.push(
        match method {
            MergeMethod::Merge => "--merge",
            MergeMethod::Squash => "--squash",
            MergeMethod::Rebase => "--rebase",
        }
        .into(),
    );
    if delete_branch {
        a.push("--delete-branch".into());
    }
    a
}

/// Which merge buttons the repository allows.
pub fn merge_settings(repo: &str) -> Vec<String> {
    v(&[
        "repo",
        "view",
        repo,
        "--json",
        "mergeCommitAllowed,squashMergeAllowed,rebaseMergeAllowed",
    ])
}

/// The repository's labels with their colours.
pub fn label_list(repo: &str) -> Vec<String> {
    v(&[
        "label",
        "list",
        "-R",
        repo,
        "--limit",
        "200",
        "--json",
        "name,color",
    ])
}

/// Who can be assigned (and so asked to review): every page of the repository's assignees.
pub fn assignees(repo: &str) -> Vec<String> {
    v(&[
        "api",
        "--paginate",
        &format!("repos/{repo}/assignees?per_page=100"),
        "--jq",
        ".[].login",
    ])
}

/// `gh pr edit` or `gh issue edit` with one flag per name: `--add-<what>` and
/// `--remove-<what>` (`label`, `assignee`, `reviewer`).
pub fn edit(
    repo: &str,
    on: crate::forge::Item,
    what: &str,
    c: &crate::forge::Change,
) -> Vec<String> {
    let (noun, n) = match on {
        crate::forge::Item::ChangeRequest(n) => ("pr", n),
        crate::forge::Item::Issue(n) => ("issue", n),
    };
    let mut a = v(&[noun, "edit", &n.to_string(), "-R", repo]);
    for x in &c.add {
        a.push(format!("--add-{what}"));
        a.push(x.clone());
    }
    for x in &c.remove {
        a.push(format!("--remove-{what}"));
        a.push(x.clone());
    }
    a
}

/// `gh pr close` or `gh pr reopen`.
pub fn pr_state(repo: &str, number: u64, open: bool) -> Vec<String> {
    let verb = if open { "reopen" } else { "close" };
    v(&["pr", verb, &number.to_string(), "-R", repo])
}

/// Replaces a comment's text (pull request and issue comments are both issue comments to
/// GitHub's API).
pub fn comment_edit(repo: &str, id: &str, body_file: &Path) -> Vec<String> {
    let mut a = v(&[
        "api",
        "-X",
        "PATCH",
        &format!("repos/{repo}/issues/comments/{id}"),
    ]);
    a.push("-F".into());
    a.push(format!("body=@{}", body_file.to_string_lossy()));
    a
}

/// Marks a draft ready for review, or (`to_draft`) turns it back into a draft.
pub fn pr_ready(repo: &str, number: u64, to_draft: bool) -> Vec<String> {
    let mut a = v(&["pr", "ready", &number.to_string(), "-R", repo]);
    if to_draft {
        a.push("--undo".into());
    }
    a
}

pub fn pr_comment(repo: &str, number: u64, body_file: &Path) -> Vec<String> {
    let mut a = v(&["pr", "comment", &number.to_string(), "-R", repo]);
    a.push("--body-file".into());
    a.push(body_file.to_string_lossy().into_owned());
    a
}

/// Submits a review; a body is required to request changes and optional to approve.
pub fn pr_review(
    repo: &str,
    number: u64,
    kind: ReviewKind,
    body_file: Option<&Path>,
) -> Vec<String> {
    let mut a = v(&["pr", "review", &number.to_string(), "-R", repo]);
    a.push(
        match kind {
            ReviewKind::Approve => "--approve",
            ReviewKind::RequestChanges => "--request-changes",
        }
        .into(),
    );
    if let Some(f) = body_file {
        a.push("--body-file".into());
        a.push(f.to_string_lossy().into_owned());
    }
    a
}

/// One review with its comments, from a JSON file (`model::review_json`): `gh api` POST to the
/// pull request's reviews.
pub fn pr_review_submit(repo: &str, number: u64, json_file: &Path) -> Vec<String> {
    let mut a = v(&[
        "api",
        "-X",
        "POST",
        &format!("repos/{repo}/pulls/{number}/reviews"),
        "--input",
    ]);
    a.push(json_file.to_string_lossy().into_owned());
    a
}

/// A run's jobs.
pub fn run_jobs(repo: &str, run_id: u64) -> Vec<String> {
    v(&[
        "run",
        "view",
        &run_id.to_string(),
        "-R",
        repo,
        "--json",
        "jobs",
    ])
}

/// One job's whole log, as plain text.
pub fn job_log(repo: &str, job_id: u64) -> Vec<String> {
    v(&[
        "run",
        "view",
        "--job",
        &job_id.to_string(),
        "-R",
        repo,
        "--log",
    ])
}

pub fn run_cancel(repo: &str, run_id: u64) -> Vec<String> {
    v(&["run", "cancel", &run_id.to_string(), "-R", repo])
}

/// Every job again (no `--failed`).
pub fn run_rerun_all(repo: &str, run_id: u64) -> Vec<String> {
    v(&["run", "rerun", &run_id.to_string(), "-R", repo])
}

pub fn run_rerun_failed(repo: &str, run_id: u64) -> Vec<String> {
    v(&["run", "rerun", &run_id.to_string(), "-R", repo, "--failed"])
}

/// `git fetch` of a pull request's head (works for forks too): only `FETCH_HEAD` is written, so
/// its commits can be shown without creating a branch.
pub fn git_fetch_pr_head(remote: &str, number: u64) -> Vec<String> {
    vec![
        "fetch".into(),
        "--progress".into(),
        "--no-tags".into(),
        remote.into(),
        format!("refs/pull/{number}/head"),
    ]
}

/// The comments on lines of a pull request's diff (`gh api`, every page).
pub fn review_comments(repo: &str, number: u64) -> Vec<String> {
    v(&[
        "api",
        "--paginate",
        &format!("repos/{repo}/pulls/{number}/comments"),
    ])
}

/// Answers comment `id` (its thread) with the body gh reads from `body_file`.
pub fn reply_review_comment(repo: &str, number: u64, id: u64, body_file: &Path) -> Vec<String> {
    v(&[
        "api",
        "-X",
        "POST",
        &format!("repos/{repo}/pulls/{number}/comments/{id}/replies"),
        "-F",
        &format!("body=@{}", body_file.to_string_lossy()),
    ])
}

/// Comments on line `c.line` (from `c.start_line` when a range) of the new version of `c.path`;
/// the body is read by gh from `body_file`.
pub fn add_review_comment(
    repo: &str,
    number: u64,
    c: &crate::forge::NewReviewComment,
    body_file: &Path,
) -> Vec<String> {
    let mut a = v(&[
        "api",
        "-X",
        "POST",
        &format!("repos/{repo}/pulls/{number}/comments"),
        "-f",
        &format!("commit_id={}", c.commit),
        "-f",
        &format!("path={}", c.path),
        "-F",
        &format!("line={}", c.line),
        "-f",
        "side=RIGHT",
    ]);
    if c.start_line != 0 && c.start_line < c.line {
        a.extend(v(&[
            "-F",
            &format!("start_line={}", c.start_line),
            "-f",
            "start_side=RIGHT",
        ]));
    }
    a.push("-F".into());
    a.push(format!("body=@{}", body_file.to_string_lossy()));
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_is_compared_and_updated_by_number() {
        assert_eq!(
            behind("o/r", "team/next#1", "abc")[1],
            "repos/o/r/compare/team%2Fnext%231...abc?per_page=1"
        );
        assert_eq!(
            pr_update_branch("o/r", 7),
            ["pr", "update-branch", "7", "-R", "o/r"]
        );
        assert!(pr_merged_from("o/r", "-x").contains(&"--head=-x".to_string()));
    }

    #[test]
    fn merge_settings_ask_for_the_three_switches() {
        let a = merge_settings("o/r");
        assert_eq!(a[..3], ["repo", "view", "o/r"]);
        assert!(a.last().unwrap().contains("squashMergeAllowed"));
    }

    #[test]
    fn run_jobs_logs_cancel_and_rerun_name_the_run() {
        assert_eq!(
            run_jobs("o/r", 9),
            ["run", "view", "9", "-R", "o/r", "--json", "jobs"]
        );
        assert_eq!(
            job_log("o/r", 5),
            ["run", "view", "--job", "5", "-R", "o/r", "--log"]
        );
        assert_eq!(run_cancel("o/r", 9)[1], "cancel");
        assert!(!run_rerun_all("o/r", 9).contains(&"--failed".to_string()));
    }

    #[test]
    fn edits_name_each_label_person_and_reviewer() {
        use crate::forge::{Change, Item};
        let c = Change {
            add: vec!["bug".into()],
            remove: vec!["wontfix".into()],
        };
        assert_eq!(
            edit("o/r", Item::Issue(3), "label", &c),
            [
                "issue",
                "edit",
                "3",
                "-R",
                "o/r",
                "--add-label",
                "bug",
                "--remove-label",
                "wontfix"
            ]
        );
        let a = edit("o/r", Item::ChangeRequest(4), "reviewer", &c);
        assert_eq!(a[..2], ["pr", "edit"]);
        assert!(a.windows(2).any(|w| w == ["--add-reviewer", "bug"]));
        assert_eq!(pr_state("o/r", 4, false)[1], "close");
        assert_eq!(pr_state("o/r", 4, true)[1], "reopen");
        let e = comment_edit("o/r", "99", Path::new("b.md"));
        assert_eq!(e[3], "repos/o/r/issues/comments/99");
        assert_eq!(e[5], "body=@b.md");
        assert!(label_list("o/r").contains(&"name,color".to_string()));
        assert!(assignees("o/r").contains(&"repos/o/r/assignees?per_page=100".to_string()));
    }

    #[test]
    fn a_review_posts_its_json_and_closed_issues_ask_for_closed() {
        let a = pr_review_submit("o/r", 4, Path::new("r.json"));
        assert_eq!(a[..4], ["api", "-X", "POST", "repos/o/r/pulls/4/reviews"]);
        assert_eq!(a[4..], ["--input", "r.json"]);
        let c = issue_list_in("o/r", "closed");
        assert!(c.windows(2).any(|w| w == ["--state", "closed"]));
    }

    #[test]
    fn reads_name_the_repo_and_ask_for_json() {
        for a in [
            pr_list("o/r"),
            pr_view("o/r", 5),
            pr_checks("o/r", 5),
            run_list("o/r", "main"),
            issue_list("o/r"),
        ] {
            let r = a.iter().position(|x| x == "-R").expect("-R");
            assert_eq!(a[r + 1], "o/r");
            assert_eq!(a[a.len() - 2], "--json");
        }
        assert_eq!(
            auth_status(),
            [
                "auth",
                "status",
                "--hostname",
                "github.com",
                "--json",
                "hosts"
            ]
        );
        assert!(!auth_status().iter().any(|a| a.contains("token")));
        assert_eq!(
            default_branch("o/r"),
            ["repo", "view", "o/r", "--json", "defaultBranchRef"]
        );
        assert_eq!(
            &run_list("o/r", "feat/x")[4..7],
            ["--branch", "feat/x", "--limit"]
        );
    }

    #[test]
    fn create_carries_user_text_as_arguments_and_a_file() {
        let pr = NewPr {
            head: "feat/x".into(),
            base: "main".into(),
            title: "--draft; rm -rf / \"quoted\"".into(),
            body: "ignored here".into(),
            draft: true,
            reviewers: vec!["alice".into(), "org/team".into()],
            labels: vec!["bug fix".into()],
            assignees: Vec::new(),
        };
        let a = pr_create("o/r", &pr, Path::new("/tmp/b o d y.md"));
        assert_eq!(
            a,
            [
                "pr",
                "create",
                "-R",
                "o/r",
                "--head",
                "feat/x",
                "--base",
                "main",
                "--title",
                "--draft; rm -rf / \"quoted\"",
                "--body-file",
                "/tmp/b o d y.md",
                "--draft",
                "--reviewer",
                "alice",
                "--reviewer",
                "org/team",
                "--label",
                "bug fix"
            ]
        );
        let plain = pr_create(
            "o/r",
            &NewPr {
                draft: false,
                ..pr.clone()
            },
            Path::new("b"),
        );
        assert!(!plain.contains(&"--draft".to_string()));
    }

    #[test]
    fn actions() {
        assert_eq!(pr_checkout("o/r", 7), ["pr", "checkout", "7", "-R", "o/r"]);
        assert_eq!(
            pr_merge("o/r", 7, MergeMethod::Squash, true),
            [
                "pr",
                "merge",
                "7",
                "-R",
                "o/r",
                "--squash",
                "--delete-branch"
            ]
        );
        assert_eq!(
            pr_merge("o/r", 7, MergeMethod::Merge, false),
            ["pr", "merge", "7", "-R", "o/r", "--merge"]
        );
        assert_eq!(
            pr_merge("o/r", 7, MergeMethod::Rebase, false)[5],
            "--rebase"
        );
        assert_eq!(pr_ready("o/r", 7, false), ["pr", "ready", "7", "-R", "o/r"]);
        assert_eq!(
            pr_ready("o/r", 7, true),
            ["pr", "ready", "7", "-R", "o/r", "--undo"]
        );
        assert_eq!(
            pr_comment("o/r", 7, Path::new("c.md")),
            ["pr", "comment", "7", "-R", "o/r", "--body-file", "c.md"]
        );
        assert_eq!(
            pr_review("o/r", 7, ReviewKind::Approve, None),
            ["pr", "review", "7", "-R", "o/r", "--approve"]
        );
        assert_eq!(
            pr_review(
                "o/r",
                7,
                ReviewKind::RequestChanges,
                Some(Path::new("r.md"))
            ),
            [
                "pr",
                "review",
                "7",
                "-R",
                "o/r",
                "--request-changes",
                "--body-file",
                "r.md"
            ]
        );
        assert_eq!(
            run_rerun_failed("o/r", 42),
            ["run", "rerun", "42", "-R", "o/r", "--failed"]
        );
        assert_eq!(
            git_fetch_pr_head("origin", 9),
            [
                "fetch",
                "--progress",
                "--no-tags",
                "origin",
                "refs/pull/9/head"
            ]
        );
    }
}
