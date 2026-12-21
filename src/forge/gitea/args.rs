//! Argument vectors for `tea` (Gitea's CLI, which also serves Forgejo), pure and tested. Reads use
//! tea's `--output json` (`pulls list`, `issues list`, `releases list`, `login list`); actions use
//! argument vectors. The maintainer permits descriptions, comments and review text in argv
//! for tea (2026-12-16); credentials are never passed there.
//!
//! Checked against tea's CLI documentation and source (2026-12-16): `--output` accepts simple,
//! table, csv, tsv, yaml, json; list commands take `--fields`, `--state`, `--limit`, `--repo`,
//! `--login`; `pulls merge` takes `--style merge|rebase|squash`; `pulls create` honours
//! `--output json` from tea's PR #1111 on.

/// How many open pull requests and issues are listed.
pub const LIST_LIMIT: &str = "100";
/// The pull request columns read (`model::PullRow`).
pub const PULL_FIELDS: &str =
    "index,title,state,author,url,head,base,updated,assignees,labels,ci,body";
/// The issue columns read (`model::IssueRow`).
pub const ISSUE_FIELDS: &str = "index,title,author,labels,url,updated";

fn v(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

/// `--repo owner/name` and, when known, the saved login to use (`--login <name>`).
fn target(mut a: Vec<String>, repo: &str, login: Option<&str>) -> Vec<String> {
    a.extend(["--repo".to_string(), repo.to_string()]);
    if let Some(l) = login {
        a.extend(["--login".to_string(), l.to_string()]);
    }
    a
}

fn json(mut a: Vec<String>) -> Vec<String> {
    a.extend(v(&["--output", "json"]));
    a
}

/// Pull requests in `state` (`open`, or `all` to find one by number).
pub fn pulls_list(repo: &str, login: Option<&str>, state: &str) -> Vec<String> {
    let a = v(&[
        "pulls",
        "list",
        "--state",
        state,
        "--limit",
        LIST_LIMIT,
        "--fields",
        PULL_FIELDS,
    ]);
    json(target(a, repo, login))
}

pub fn issues_list(repo: &str, login: Option<&str>) -> Vec<String> {
    let a = v(&[
        "issues",
        "list",
        "--state",
        "open",
        "--limit",
        LIST_LIMIT,
        "--fields",
        ISSUE_FIELDS,
    ]);
    json(target(a, repo, login))
}

pub fn releases_list(repo: &str, login: Option<&str>) -> Vec<String> {
    json(target(v(&["releases", "list"]), repo, login))
}

/// The saved logins (name, URL, user): who is signed in where.
pub fn login_list() -> Vec<String> {
    json(v(&["login", "list"]))
}

/// Opens a pull request, including the user's description.
/// Opens a pull request; `title` is the one to send (a draft's carries Gitea's `WIP:` prefix).
pub fn pulls_create(
    repo: &str,
    login: Option<&str>,
    new: &crate::forge::types::NewChangeRequest,
    title: &str,
) -> Vec<String> {
    let mut a = v(&[
        "pulls",
        "create",
        "--head",
        &new.head,
        "--base",
        &new.base,
        "--title",
        title,
        "--description",
        &new.body,
    ]);
    // Comma-separated, as tea's shared create flags read them.
    for (flag, names) in [("--labels", &new.labels), ("--assignees", &new.assignees)] {
        if !names.is_empty() {
            a.push(flag.into());
            a.push(names.join(","));
        }
    }
    json(target(a, repo, login))
}

pub fn pulls_checkout(repo: &str, login: Option<&str>, index: u64) -> Vec<String> {
    target(v(&["pulls", "checkout", &index.to_string()]), repo, login)
}

pub fn pulls_merge(repo: &str, login: Option<&str>, index: u64, style: &str) -> Vec<String> {
    target(
        v(&["pulls", "merge", &index.to_string(), "--style", style]),
        repo,
        login,
    )
}

/// Put options before the positional text and terminate them so a leading '-' stays text.
pub fn comment(repo: &str, login: Option<&str>, index: u64, body: &str) -> Vec<String> {
    let mut a = target(v(&["comment"]), repo, login);
    a.extend(v(&["--", &index.to_string(), body]));
    a
}

pub fn review(
    repo: &str,
    login: Option<&str>,
    index: u64,
    approve: bool,
    body: &str,
) -> Vec<String> {
    let verb = if approve { "approve" } else { "reject" };
    let mut a = target(v(&["pulls", verb]), repo, login);
    a.extend(v(&["--", &index.to_string()]));
    if !body.is_empty() {
        a.push(body.to_string());
    }
    a
}

/// `tea api` (tea 0.12 and later; `-d` needs 0.15): a REST call on the host's saved login,
/// the endpoint last.
fn api(repo: &str, login: Option<&str>, extra: &[&str], endpoint: String) -> Vec<String> {
    let mut a = target(v(&["api"]), repo, login);
    a.extend(v(extra));
    a.push(endpoint);
    a
}

/// Changes a pull request's title from a JSON file (`{"title": ...}`): a draft's `WIP:` prefix.
pub fn pull_edit(
    repo: &str,
    login: Option<&str>,
    index: u64,
    body_file: &std::path::Path,
) -> Vec<String> {
    let data = format!("@{}", body_file.to_string_lossy());
    api(
        repo,
        login,
        &["-X", "PATCH", "-d", &data],
        format!("repos/{repo}/pulls/{index}"),
    )
}

/// An issue's (or pull request's) comments, oldest first.
pub fn issue_comments(repo: &str, login: Option<&str>, index: u64) -> Vec<String> {
    api(
        repo,
        login,
        &[],
        format!("repos/{repo}/issues/{index}/comments"),
    )
}

/// One issue.
pub fn issue_get(repo: &str, login: Option<&str>, index: u64) -> Vec<String> {
    api(repo, login, &[], format!("repos/{repo}/issues/{index}"))
}

/// Changes an issue from a JSON file (`{"state": "closed"}`).
pub fn issue_edit(
    repo: &str,
    login: Option<&str>,
    index: u64,
    body_file: &std::path::Path,
) -> Vec<String> {
    let data = format!("@{}", body_file.to_string_lossy());
    api(
        repo,
        login,
        &["-X", "PATCH", "-d", &data],
        format!("repos/{repo}/issues/{index}"),
    )
}

/// Opens an issue from a JSON file (`{"title", "body"}`), so typed text is never an argument.
pub fn issue_create(repo: &str, login: Option<&str>, body_file: &std::path::Path) -> Vec<String> {
    let data = format!("@{}", body_file.to_string_lossy());
    api(
        repo,
        login,
        &["-X", "POST", "-d", &data],
        format!("repos/{repo}/issues"),
    )
}

/// A pull request's reviews (N3a).
pub fn reviews(repo: &str, login: Option<&str>, index: u64) -> Vec<String> {
    api(
        repo,
        login,
        &[],
        format!("repos/{repo}/pulls/{index}/reviews"),
    )
}

/// One review's comments on lines.
pub fn review_comments(repo: &str, login: Option<&str>, index: u64, review: u64) -> Vec<String> {
    api(
        repo,
        login,
        &[],
        format!("repos/{repo}/pulls/{index}/reviews/{review}/comments"),
    )
}

/// Submits a review from the JSON body in `body_file` (`model::review_body`).
pub fn review_with_comments(
    repo: &str,
    login: Option<&str>,
    index: u64,
    body_file: &std::path::Path,
) -> Vec<String> {
    let data = format!("@{}", body_file.to_string_lossy());
    api(
        repo,
        login,
        &["-X", "POST", "-d", &data],
        format!("repos/{repo}/pulls/{index}/reviews"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_calls_are_api_paths_with_typed_text_in_a_file() {
        let f = std::path::Path::new("b.json");
        assert_eq!(
            issue_get("o/r", None, 4).last().unwrap(),
            "repos/o/r/issues/4"
        );
        assert_eq!(
            issue_comments("o/r", None, 4).last().unwrap(),
            "repos/o/r/issues/4/comments"
        );
        let e = issue_edit("o/r", None, 4, f);
        assert!(e.contains(&"PATCH".to_string()) && e.contains(&"@b.json".to_string()));
        let c = issue_create("o/r", None, f);
        assert!(c.contains(&"POST".to_string()) && c.last().unwrap() == "repos/o/r/issues");
    }

    #[test]
    fn a_draft_is_a_title_patch_from_a_file() {
        let a = pull_edit("o/r", None, 4, std::path::Path::new("t.json"));
        assert!(a.windows(2).any(|w| w == ["-X", "PATCH"]));
        assert!(a.contains(&"@t.json".to_string()));
        assert_eq!(a.last().unwrap(), "repos/o/r/pulls/4");
    }

    #[test]
    fn reads_ask_for_json_and_name_the_repo_and_login() {
        for a in [
            pulls_list("o/r", Some("cb"), "open"),
            issues_list("o/r", Some("cb")),
            releases_list("o/r", Some("cb")),
            login_list(),
        ] {
            assert!(
                a.ends_with(&["--output".to_string(), "json".to_string()]),
                "{a:?}"
            );
        }
        let a = pulls_list("o/r", Some("cb"), "open");
        assert!(a.windows(2).any(|w| w == ["--repo", "o/r"]));
        assert!(a.windows(2).any(|w| w == ["--login", "cb"]));
        assert!(!pulls_list("o/r", None, "all").contains(&"--login".to_string()));
    }

    #[test]
    fn actions() {
        assert_eq!(
            pulls_merge("o/r", None, 4, "squash"),
            v(&["pulls", "merge", "4", "--style", "squash", "--repo", "o/r"])
        );
        assert_eq!(
            review("o/r", Some("cb"), 4, true, ""),
            v(&[
                "pulls", "approve", "--repo", "o/r", "--login", "cb", "--", "4"
            ])
        );
        let mut new = crate::forge::types::NewChangeRequest {
            head: "feat".into(),
            base: "main".into(),
            title: "Add it".into(),
            body: "A description\nwith two lines".into(),
            draft: false,
            reviewers: Vec::new(),
            labels: Vec::new(),
            assignees: Vec::new(),
        };
        let c = pulls_create("o/r", None, &new, "Add it");
        assert!(c.windows(2).any(|w| w == ["--title", "Add it"]));
        assert!(!c.iter().any(|a| a == "--labels" || a == "--assignees"));
        assert!(
            c.windows(2)
                .any(|w| w == ["--description", "A description\nwith two lines"])
        );
        new.labels = vec!["bug".into(), "ui".into()];
        new.assignees = vec!["alice".into()];
        let c = pulls_create("o/r", None, &new, "WIP: Add it");
        assert!(c.windows(2).any(|w| w == ["--title", "WIP: Add it"]));
        assert!(c.windows(2).any(|w| w == ["--labels", "bug,ui"]));
        assert!(c.windows(2).any(|w| w == ["--assignees", "alice"]));
        assert_eq!(
            comment("o/r", None, 2, "--body; $x"),
            v(&["comment", "--repo", "o/r", "--", "2", "--body; $x"])
        );
        assert_eq!(
            review("o/r", None, 2, false, "please fix"),
            v(&["pulls", "reject", "--repo", "o/r", "--", "2", "please fix"])
        );
    }
}
