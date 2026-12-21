//! Argument vectors for `glab`, pure and tested. Only commands with machine output are used for
//! reads (`--output json`, or `glab api`, which prints the REST API's JSON); actions use glab's
//! own commands where they take no free text, and `glab api` with `-F field=@file` where they do,
//! so text a user typed reaches GitLab from a file, never as an argument.
//!
//! Checked against glab's documentation (2026-12-16): `mr list`, `mr view`, `issue list`,
//! `release list`, `ci list` and `auth status` take `--output json`; `glab api` takes
//! `--hostname`, `-X`, `-f` and `-F key=@file`; `auth login` takes `--hostname` and `--stdin`.

use std::path::Path;

use crate::forge::types::{MergeMethod, NewChangeRequest};

/// How many open merge requests and issues are listed.
pub const LIST_LIMIT: &str = "100";

fn v(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

/// A project path as one REST path segment (`group/sub/proj` -> `group%2Fsub%2Fproj`).
pub fn encode_project(repo: &str) -> String {
    let mut out = String::new();
    for b in repo.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `glab api --hostname <host> <path>`: a GET, JSON out.
pub fn api_get(host: &str, path: &str) -> Vec<String> {
    v(&["api", "--hostname", host, path])
}

fn api_post(host: &str, path: &str) -> Vec<String> {
    v(&["api", "--hostname", host, "-X", "POST", path])
}

fn project(repo: &str) -> String {
    format!("projects/{}", encode_project(repo))
}

/// The signed-in user (`username`), for availability and accounts.
pub fn user(host: &str) -> Vec<String> {
    api_get(host, "user")
}

/// The project, for its default branch.
pub fn project_view(host: &str, repo: &str) -> Vec<String> {
    api_get(host, &project(repo))
}

pub fn mr_list(repo: &str) -> Vec<String> {
    v(&[
        "mr",
        "list",
        "-R",
        repo,
        "--per-page",
        LIST_LIMIT,
        "--output",
        "json",
    ])
}

pub fn mr_view(repo: &str, iid: u64) -> Vec<String> {
    v(&[
        "mr",
        "view",
        &iid.to_string(),
        "-R",
        repo,
        "--output",
        "json",
    ])
}

pub fn mr_approvals(host: &str, repo: &str, iid: u64) -> Vec<String> {
    api_get(
        host,
        &format!("{}/merge_requests/{iid}/approvals", project(repo)),
    )
}

pub fn mr_commits(host: &str, repo: &str, iid: u64) -> Vec<String> {
    api_get(
        host,
        &format!("{}/merge_requests/{iid}/commits", project(repo)),
    )
}

/// The jobs of one pipeline: a merge request's checks.
pub fn pipeline_jobs(host: &str, repo: &str, pipeline: u64) -> Vec<String> {
    api_get(
        host,
        &format!("{}/pipelines/{pipeline}/jobs", project(repo)),
    )
}

/// Pipelines for `branch` at commit `sha`, newest first.
pub fn ci_list(repo: &str, branch: &str, sha: &str) -> Vec<String> {
    v(&[
        "ci", "list", "-R", repo, "--ref", branch, "--sha", sha, "--output", "json",
    ])
}

pub fn issue_list(repo: &str) -> Vec<String> {
    v(&[
        "issue",
        "list",
        "-R",
        repo,
        "--per-page",
        LIST_LIMIT,
        "--output",
        "json",
    ])
}

/// `glab issue list --closed`: the most recently closed issues.
pub fn issue_list_closed(repo: &str) -> Vec<String> {
    let mut a = issue_list(repo);
    a.push("--closed".into());
    a
}

pub fn release_list(repo: &str) -> Vec<String> {
    v(&["release", "list", "-R", repo, "--output", "json"])
}

/// Opens a merge request through the API, the description read from `body_file`. A draft is a
/// title starting `Draft:` (GitLab's own rule). Reviewers need user ids, so they are not sent.
pub fn mr_create(host: &str, repo: &str, new: &NewChangeRequest, body_file: &Path) -> Vec<String> {
    let mut a = api_post(host, &format!("{}/merge_requests", project(repo)));
    let title = if new.draft && !new.title.starts_with("Draft:") {
        format!("Draft: {}", new.title)
    } else {
        new.title.clone()
    };
    for (k, val) in [
        ("source_branch", new.head.as_str()),
        ("target_branch", new.base.as_str()),
        ("title", title.as_str()),
    ] {
        a.push("-f".into());
        a.push(format!("{k}={val}"));
    }
    a.push("-F".into());
    a.push(format!("description=@{}", body_file.to_string_lossy()));
    if !new.labels.is_empty() {
        a.push("-f".into());
        a.push(format!("labels={}", new.labels.join(",")));
    }
    a
}

pub fn mr_checkout(repo: &str, iid: u64) -> Vec<String> {
    v(&["mr", "checkout", &iid.to_string(), "-R", repo])
}

pub fn mr_merge(repo: &str, iid: u64, method: MergeMethod, delete_branch: bool) -> Vec<String> {
    let mut a = v(&["mr", "merge", &iid.to_string(), "-R", repo, "--yes"]);
    match method {
        MergeMethod::Merge => {}
        MergeMethod::Squash => a.push("--squash".into()),
        MergeMethod::Rebase => a.push("--rebase".into()),
    }
    if delete_branch {
        a.push("--remove-source-branch".into());
    }
    a
}

/// Marks a merge request as a draft, or ready.
pub fn mr_draft(repo: &str, iid: u64, draft: bool) -> Vec<String> {
    v(&[
        "mr",
        "update",
        &iid.to_string(),
        "-R",
        repo,
        if draft { "--draft" } else { "--ready" },
    ])
}

/// A comment (a "note"), its text read from `body_file`.
pub fn mr_note(host: &str, repo: &str, iid: u64, body_file: &Path) -> Vec<String> {
    let mut a = api_post(
        host,
        &format!("{}/merge_requests/{iid}/notes", project(repo)),
    );
    a.push("-F".into());
    a.push(format!("body=@{}", body_file.to_string_lossy()));
    a
}

/// Every thread of a merge request, every page (N3a).
pub fn mr_discussions(host: &str, repo: &str, iid: u64) -> Vec<String> {
    let mut a = api_get(
        host,
        &format!("{}/merge_requests/{iid}/discussions", project(repo)),
    );
    a.push("--paginate".into());
    a
}

/// Starts a thread on a line from the JSON body in `body_file` (`model::new_diff_note`).
pub fn mr_new_discussion(host: &str, repo: &str, iid: u64, body_file: &Path) -> Vec<String> {
    let mut a = api_post(
        host,
        &format!("{}/merge_requests/{iid}/discussions", project(repo)),
    );
    a.extend(v(&["-H", "Content-Type: application/json", "--input"]));
    a.push(body_file.to_string_lossy().into_owned());
    a
}

/// Adds a draft note (a pending review comment) from a JSON file (`model::new_draft_note`).
pub fn mr_draft_note(host: &str, repo: &str, iid: u64, body_file: &Path) -> Vec<String> {
    let mut a = api_post(
        host,
        &format!("{}/merge_requests/{iid}/draft_notes", project(repo)),
    );
    a.extend(v(&["-H", "Content-Type: application/json", "--input"]));
    a.push(body_file.to_string_lossy().into_owned());
    a
}

/// Publishes every draft note of the merge request at once: one notice for the author.
pub fn mr_publish_drafts(host: &str, repo: &str, iid: u64) -> Vec<String> {
    api_post(
        host,
        &format!(
            "{}/merge_requests/{iid}/draft_notes/bulk_publish",
            project(repo)
        ),
    )
}

/// Answers thread `discussion` with the text in `body_file`.
pub fn mr_reply(
    host: &str,
    repo: &str,
    iid: u64,
    discussion: &str,
    body_file: &Path,
) -> Vec<String> {
    let mut a = api_post(
        host,
        &format!(
            "{}/merge_requests/{iid}/discussions/{discussion}/notes",
            project(repo)
        ),
    );
    a.push("-F".into());
    a.push(format!("body=@{}", body_file.to_string_lossy()));
    a
}

/// A merge request's comments ("notes"), every page (sorted oldest first by the parser).
pub fn mr_notes(host: &str, repo: &str, iid: u64) -> Vec<String> {
    let mut a = api_get(
        host,
        &format!("{}/merge_requests/{iid}/notes", project(repo)),
    );
    a.push("--paginate".into());
    a
}

/// One issue.
pub fn issue_view(host: &str, repo: &str, iid: u64) -> Vec<String> {
    api_get(host, &format!("{}/issues/{iid}", project(repo)))
}

/// An issue's comments, every page (sorted by the parser).
pub fn issue_notes(host: &str, repo: &str, iid: u64) -> Vec<String> {
    let mut a = api_get(host, &format!("{}/issues/{iid}/notes", project(repo)));
    a.push("--paginate".into());
    a
}

/// A comment on an issue, its text read from `body_file`.
pub fn issue_note(host: &str, repo: &str, iid: u64, body_file: &Path) -> Vec<String> {
    let mut a = api_post(host, &format!("{}/issues/{iid}/notes", project(repo)));
    a.push("-F".into());
    a.push(format!("body=@{}", body_file.to_string_lossy()));
    a
}

/// Closes or reopens an issue.
pub fn issue_state(host: &str, repo: &str, iid: u64, open: bool) -> Vec<String> {
    let mut a = v(&["api", "--hostname", host, "-X", "PUT"]);
    a.push(format!("{}/issues/{iid}", project(repo)));
    a.push("-f".into());
    a.push(format!(
        "state_event={}",
        if open { "reopen" } else { "close" }
    ));
    a
}

/// A new issue, title and description each read from a file.
pub fn issue_create(host: &str, repo: &str, title_file: &Path, body_file: &Path) -> Vec<String> {
    let mut a = api_post(host, &format!("{}/issues", project(repo)));
    a.push("-F".into());
    a.push(format!("title=@{}", title_file.to_string_lossy()));
    a.push("-F".into());
    a.push(format!("description=@{}", body_file.to_string_lossy()));
    a
}

/// The project's labels with their colours, every page.
pub fn label_list(host: &str, repo: &str) -> Vec<String> {
    let mut a = api_get(host, &format!("{}/labels?per_page=100", project(repo)));
    a.push("--paginate".into());
    a
}

/// Everyone who can be assigned or asked to review (inherited members too), every page.
pub fn members(host: &str, repo: &str) -> Vec<String> {
    let mut a = api_get(host, &format!("{}/members/all?per_page=100", project(repo)));
    a.push("--paginate".into());
    a
}

/// `glab mr update` or `glab issue update` adding and taking away labels (`--label`,
/// `--unlabel`), assignees or reviewers (`+name` / `-name`, glab's own prefixes).
pub fn update(
    repo: &str,
    on: crate::forge::Item,
    what: &str,
    c: &crate::forge::Change,
) -> Vec<String> {
    let (noun, n) = match on {
        crate::forge::Item::ChangeRequest(n) => ("mr", n),
        crate::forge::Item::Issue(n) => ("issue", n),
    };
    let mut a = v(&[noun, "update", &n.to_string(), "-R", repo]);
    if what == "label" {
        if !c.add.is_empty() {
            a.push("--label".into());
            a.push(c.add.join(","));
        }
        if !c.remove.is_empty() {
            a.push("--unlabel".into());
            a.push(c.remove.join(","));
        }
        return a;
    }
    for x in &c.add {
        a.push(format!("--{what}"));
        a.push(format!("+{x}"));
    }
    for x in &c.remove {
        a.push(format!("--{what}"));
        a.push(format!("-{x}"));
    }
    a
}

/// `glab mr close` or `glab mr reopen`.
pub fn mr_state(repo: &str, iid: u64, open: bool) -> Vec<String> {
    let verb = if open { "reopen" } else { "close" };
    v(&["mr", verb, &iid.to_string(), "-R", repo])
}

/// Replaces a note's text on a merge request or an issue.
pub fn note_edit(
    host: &str,
    repo: &str,
    on: crate::forge::Item,
    id: &str,
    body_file: &Path,
) -> Vec<String> {
    let thing = match on {
        crate::forge::Item::ChangeRequest(n) => format!("merge_requests/{n}"),
        crate::forge::Item::Issue(n) => format!("issues/{n}"),
    };
    let mut a = v(&["api", "--hostname", host, "-X", "PUT"]);
    a.push(format!("{}/{thing}/notes/{id}", project(repo)));
    a.push("-F".into());
    a.push(format!("body=@{}", body_file.to_string_lossy()));
    a
}

pub fn mr_approve(repo: &str, iid: u64) -> Vec<String> {
    v(&["mr", "approve", &iid.to_string(), "-R", repo])
}

/// Runs a pipeline's failed jobs again.
/// A pipeline's jobs, every page.
pub fn pipeline_jobs_all(host: &str, repo: &str, pipeline: u64) -> Vec<String> {
    let mut a = api_get(
        host,
        &format!("{}/pipelines/{pipeline}/jobs?per_page=100", project(repo)),
    );
    a.push("--paginate".into());
    a
}

/// One job's log, as plain text.
pub fn job_trace(host: &str, repo: &str, job: u64) -> Vec<String> {
    api_get(host, &format!("{}/jobs/{job}/trace", project(repo)))
}

pub fn pipeline_cancel(host: &str, repo: &str, pipeline: u64) -> Vec<String> {
    api_post(
        host,
        &format!("{}/pipelines/{pipeline}/cancel", project(repo)),
    )
}

pub fn pipeline_retry(host: &str, repo: &str, pipeline: u64) -> Vec<String> {
    api_post(
        host,
        &format!("{}/pipelines/{pipeline}/retry", project(repo)),
    )
}

/// `glab auth login` reading the token from standard input: never an argument, never logged.
/// glab keeps it in the system keyring (no `--insecure-storage`: the app writes no token file).
pub fn paste_login(host: &str) -> Vec<String> {
    v(&[
        "auth",
        "login",
        "--hostname",
        host,
        "--stdin",
        "--git-protocol",
        "https",
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_jobs_traces_and_cancel_are_api_paths() {
        assert!(
            pipeline_jobs("h", "g/p", 7)
                .iter()
                .any(|x| x.starts_with("projects/g%2Fp/pipelines/7/jobs"))
        );
        assert!(job_trace("h", "g/p", 3).contains(&"projects/g%2Fp/jobs/3/trace".to_string()));
        assert!(
            pipeline_cancel("h", "g/p", 7)
                .contains(&"projects/g%2Fp/pipelines/7/cancel".to_string())
        );
    }

    #[test]
    fn updates_use_glab_words_and_prefixes() {
        use crate::forge::{Change, Item};
        let c = Change {
            add: vec!["a".into(), "b".into()],
            remove: vec!["c".into()],
        };
        assert_eq!(
            update("g/p", Item::Issue(2), "label", &c),
            [
                "issue",
                "update",
                "2",
                "-R",
                "g/p",
                "--label",
                "a,b",
                "--unlabel",
                "c"
            ]
        );
        let r = update("g/p", Item::ChangeRequest(5), "reviewer", &c);
        assert_eq!(r[..2], ["mr", "update"]);
        assert!(r.windows(2).any(|w| w == ["--reviewer", "+a"]));
        assert!(r.windows(2).any(|w| w == ["--reviewer", "-c"]));
        assert_eq!(mr_state("g/p", 5, false)[1], "close");
        let e = note_edit("h", "g/p", Item::ChangeRequest(5), "77", Path::new("b"));
        assert!(e.contains(&"projects/g%2Fp/merge_requests/5/notes/77".to_string()));
        assert!(label_list("h", "g/p").contains(&"--paginate".to_string()));
        assert!(
            members("h", "g/p")[1..]
                .iter()
                .any(|x| x.contains("members/all"))
        );
    }

    #[test]
    fn draft_notes_post_then_publish_in_one_go() {
        let a = mr_draft_note("gitlab.com", "g/p", 3, std::path::Path::new("n.json"));
        assert!(
            a.iter()
                .any(|x| x == "projects/g%2Fp/merge_requests/3/draft_notes")
        );
        assert_eq!(a.last().unwrap(), "n.json");
        let p = mr_publish_drafts("gitlab.com", "g/p", 3);
        assert!(p.iter().any(|x| x.ends_with("/draft_notes/bulk_publish")));
        assert!(issue_list_closed("g/p").contains(&"--closed".to_string()));
    }

    #[test]
    fn nested_groups_are_one_encoded_segment() {
        assert_eq!(encode_project("g/sub/p.x"), "g%2Fsub%2Fp.x");
        assert_eq!(
            mr_approvals("gitlab.example.org", "g/sub/p", 7),
            [
                "api",
                "--hostname",
                "gitlab.example.org",
                "projects/g%2Fsub%2Fp/merge_requests/7/approvals"
            ]
        );
    }

    #[test]
    fn reads_ask_for_json() {
        for a in [
            mr_list("g/p"),
            mr_view("g/p", 1),
            issue_list("g/p"),
            release_list("g/p"),
            ci_list("g/p", "main", "abc"),
        ] {
            assert!(
                a.ends_with(&["--output".to_string(), "json".to_string()]),
                "{a:?}"
            );
            assert!(a.contains(&"g/p".to_string()));
        }
    }

    #[test]
    fn user_text_goes_in_files_and_drafts_by_title() {
        let f = Path::new("/tmp/body.txt");
        let a = mr_create(
            "gitlab.com",
            "g/p",
            &NewChangeRequest {
                head: "feat".into(),
                base: "main".into(),
                title: "Add it".into(),
                body: "secret words".into(),
                draft: true,
                labels: vec!["a".into(), "b".into()],
                ..Default::default()
            },
            f,
        );
        assert!(a.contains(&"title=Draft: Add it".to_string()));
        assert!(a.contains(&format!("description=@{}", f.to_string_lossy())));
        assert!(a.contains(&"labels=a,b".to_string()));
        assert!(!a.iter().any(|x| x.contains("secret")));
        let n = mr_note("gitlab.com", "g/p", 3, f);
        assert!(n.contains(&"POST".to_string()) && n.last().unwrap().starts_with("body=@"));
    }

    #[test]
    fn issues_and_notes() {
        let f = Path::new("/tmp/b.md");
        assert_eq!(
            issue_view("gitlab.com", "g/p", 3),
            ["api", "--hostname", "gitlab.com", "projects/g%2Fp/issues/3"]
        );
        assert_eq!(
            mr_notes("h", "g/p", 3).last().map(String::as_str),
            Some("--paginate")
        );
        assert!(issue_notes("h", "g/p", 3).contains(&"projects/g%2Fp/issues/3/notes".to_string()));
        assert!(
            issue_note("h", "g/p", 3, f)
                .last()
                .unwrap()
                .starts_with("body=@")
        );
        assert_eq!(
            issue_state("h", "g/p", 3, false),
            [
                "api",
                "--hostname",
                "h",
                "-X",
                "PUT",
                "projects/g%2Fp/issues/3",
                "-f",
                "state_event=close"
            ]
        );
        assert!(issue_state("h", "g/p", 3, true).contains(&"state_event=reopen".to_string()));
        let c = issue_create("h", "g/p", f, f);
        assert!(c.iter().any(|a| a.starts_with("title=@")));
        assert!(c.iter().any(|a| a.starts_with("description=@")));
    }

    #[test]
    fn sign_in_leaves_the_token_to_glabs_keyring() {
        assert!(
            !paste_login("gitlab.com")
                .iter()
                .any(|a| a.contains("insecure"))
        );
    }

    #[test]
    fn actions() {
        assert_eq!(
            mr_merge("g/p", 4, MergeMethod::Squash, true),
            v(&[
                "mr",
                "merge",
                "4",
                "-R",
                "g/p",
                "--yes",
                "--squash",
                "--remove-source-branch"
            ])
        );
        assert_eq!(mr_draft("g/p", 4, false).last().unwrap(), "--ready");
        assert_eq!(
            paste_login("gitlab.example.org"),
            v(&[
                "auth",
                "login",
                "--hostname",
                "gitlab.example.org",
                "--stdin",
                "--git-protocol",
                "https"
            ])
        );
    }
}
