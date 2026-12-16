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
pub fn pulls_create(
    repo: &str,
    login: Option<&str>,
    head: &str,
    base: &str,
    title: &str,
    body: &str,
) -> Vec<String> {
    let a = v(&[
        "pulls",
        "create",
        "--head",
        head,
        "--base",
        base,
        "--title",
        title,
        "--description",
        body,
    ]);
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

/// Approves with no comment.
pub fn pulls_approve(repo: &str, login: Option<&str>, index: u64) -> Vec<String> {
    target(v(&["pulls", "approve", &index.to_string()]), repo, login)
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

#[cfg(test)]
mod tests {
    use super::*;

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
            pulls_approve("o/r", Some("cb"), 4),
            v(&["pulls", "approve", "4", "--repo", "o/r", "--login", "cb"])
        );
        let c = pulls_create(
            "o/r",
            None,
            "feat",
            "main",
            "Add it",
            "A description\nwith two lines",
        );
        assert!(c.windows(2).any(|w| w == ["--title", "Add it"]));
        assert!(
            c.windows(2)
                .any(|w| w == ["--description", "A description\nwith two lines"])
        );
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
