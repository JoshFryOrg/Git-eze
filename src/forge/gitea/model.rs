//! Pure parsers for `tea`'s JSON. tea's list commands print a table as JSON: an array of objects
//! whose keys are the column names in snake case and whose values are all strings
//! (`{"index": "12", ...}`); fields that hold several values (assignees, labels) are one string
//! of names separated by spaces or commas. The fixtures in `fixtures/` follow that shape and are
//! trimmed to the fields read here; nothing calls a server.

use serde::Deserialize;

use crate::forge::types::{self as t, CheckState, state};
use crate::git::GitError;

fn parse<T: for<'de> Deserialize<'de>>(what: &'static str, bytes: &[u8]) -> Result<T, GitError> {
    let text = String::from_utf8_lossy(bytes);
    let text = if text.trim().is_empty() {
        "[]"
    } else {
        text.as_ref()
    };
    serde_json::from_str(text).map_err(|e| GitError::Parse {
        what,
        detail: e.to_string(),
    })
}

/// A list field as names (`"a b"`, `"a, b"`).
fn names(s: &str) -> Vec<String> {
    s.split([' ', ','])
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_string)
        .collect()
}

fn number(what: &'static str, s: &str) -> Result<u64, GitError> {
    s.trim().parse().map_err(|_| GitError::Parse {
        what,
        detail: format!("not a number: {s:?}"),
    })
}

/// A CI status word (Gitea's commit status) as one check state.
pub fn ci_state(s: &str) -> CheckState {
    match s.trim() {
        "success" => CheckState::Pass,
        "failure" | "error" => CheckState::Fail,
        "pending" | "running" => CheckState::Pending,
        "warning" => CheckState::Neutral,
        _ => CheckState::None,
    }
}

fn pr_state(s: &str) -> String {
    match s {
        "open" => state::OPEN,
        "merged" => state::MERGED,
        _ => state::CLOSED,
    }
    .to_string()
}

/// One row of `tea pulls list --output json --fields ...`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PullRow {
    pub index: String,
    pub title: String,
    pub state: String,
    pub author: String,
    pub url: String,
    pub head: String,
    pub base: String,
    pub updated: String,
    pub assignees: String,
    pub labels: String,
    pub ci: String,
    pub body: String,
}

impl PullRow {
    /// A head written `owner:branch` comes from a fork.
    fn fork_and_branch(&self) -> (bool, String) {
        match self.head.split_once(':') {
            Some((_, b)) => (true, b.to_string()),
            None => (false, self.head.clone()),
        }
    }

    pub fn neutral(&self) -> Result<t::ChangeRequest, GitError> {
        let (from_fork, head_branch) = self.fork_and_branch();
        Ok(t::ChangeRequest {
            number: number("tea pulls list", &self.index)?,
            title: self.title.clone(),
            author: t::ForgeUser::new(self.author.clone()),
            assignees: names(&self.assignees)
                .into_iter()
                .map(t::ForgeUser::new)
                .collect(),
            state: pr_state(&self.state),
            // tea's list shows no draft flag: Gitea's own `WIP:` title prefix is it (D3, C).
            is_draft: t::wip_title(&self.title),
            review_decision: String::new(),
            review_requests: Vec::new(),
            checks_state: ci_state(&self.ci),
            head_branch,
            head_sha: String::new(),
            base_branch: self.base.clone(),
            from_fork,
            url: self.url.clone(),
            updated_at: self.updated.clone(),
        })
    }

    /// The detail tea can give: the list row (there is no machine-readable `pulls view`), with
    /// its body and labels; commits and files are read from git by the view.
    pub fn detail(&self) -> Result<t::ChangeRequestDetail, GitError> {
        let cr = self.neutral()?;
        Ok(t::ChangeRequestDetail {
            number: cr.number,
            title: cr.title,
            body: self.body.clone(),
            author: cr.author,
            state: cr.state,
            is_draft: cr.is_draft,
            labels: names(&self.labels),
            head_branch: cr.head_branch,
            base_branch: cr.base_branch,
            from_fork: cr.from_fork,
            url: cr.url,
            ..Default::default()
        })
    }
}

pub fn parse_pull_rows(bytes: &[u8]) -> Result<Vec<PullRow>, GitError> {
    parse("tea pulls list", bytes)
}

/// The open pull requests (tea is asked for open ones; any other row is dropped).
pub fn parse_pulls(bytes: &[u8]) -> Result<Vec<t::ChangeRequest>, GitError> {
    parse_pull_rows(bytes)?
        .iter()
        .filter(|r| r.state.is_empty() || r.state == "open")
        .map(PullRow::neutral)
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct IssueRow {
    pub index: String,
    pub title: String,
    pub author: String,
    pub labels: String,
    pub url: String,
    pub updated: String,
}

pub fn parse_issues(bytes: &[u8]) -> Result<Vec<t::Issue>, GitError> {
    let rows: Vec<IssueRow> = parse("tea issues list", bytes)?;
    rows.into_iter()
        .map(|r| {
            Ok(t::Issue {
                number: number("tea issues list", &r.index)?,
                title: r.title,
                author: t::ForgeUser::new(r.author),
                labels: names(&r.labels),
                url: r.url,
                updated_at: r.updated,
                parent: None,
                assignees: Vec::new(),
            })
        })
        .collect()
}

/// One row of `tea releases list --output json` (no `--fields` there; tea's own header names,
/// snake-cased with their odd separators, are read as they come).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ReleaseRow {
    #[serde(alias = "tag-_name", alias = "tag_name", alias = "tag-name")]
    pub tag: String,
    pub title: String,
    #[serde(
        alias = "published _at",
        alias = "published_at",
        alias = "published-at"
    )]
    pub published: String,
    /// `draft`, `prerelease` or empty.
    pub status: String,
}

/// Releases; tea gives no page address, so `url` stays empty.
pub fn parse_releases(bytes: &[u8]) -> Result<Vec<t::Release>, GitError> {
    let rows: Vec<ReleaseRow> = parse("tea releases list", bytes)?;
    Ok(rows
        .into_iter()
        .map(|r| t::Release {
            draft: r.status == "draft",
            prerelease: r.status == "prerelease",
            tag: r.tag,
            name: r.title,
            url: String::new(),
            published_at: r.published,
        })
        .collect())
}

/// One saved tea login (`tea login list --output json`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Login {
    pub name: String,
    pub url: String,
    pub user: String,
}

impl Login {
    /// The login's host, from its URL.
    pub fn host(&self) -> String {
        let rest = self
            .url
            .split_once("://")
            .map_or(self.url.as_str(), |x| x.1);
        rest.split(['/', ':'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    }
}

pub fn parse_logins(bytes: &[u8]) -> Result<Vec<Login>, GitError> {
    parse("tea login list", bytes)
}

/// The saved login for `host`, if any.
pub fn login_for(logins: &[Login], host: &str) -> Option<Login> {
    logins
        .iter()
        .find(|l| l.host().eq_ignore_ascii_case(host))
        .cloned()
}

/// The URL in `tea pulls create --output json`'s answer (newer tea); older tea prints text, which
/// gives no URL.
pub fn parse_created_url(bytes: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .and_then(|v| {
            v.get("url")
                .or_else(|| v.get("html_url"))
                .and_then(|u| u.as_str())
                .map(str::to_string)
        })
        .unwrap_or_default()
}

/// One review from `GET repos/{o}/{r}/pulls/{n}/reviews` (only its id is read; N3a).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Review {
    pub id: u64,
    pub comments_count: u64,
    pub body: String,
    /// `APPROVED`, `REQUEST_CHANGES`, `COMMENT`, `PENDING`...
    pub state: String,
    pub user: Option<Poster>,
    pub submitted_at: String,
    pub html_url: String,
}

/// One comment from `GET repos/{o}/{r}/issues/{n}/comments` (a pull request's conversation
/// is its issue's comments).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CommentRow {
    pub id: u64,
    pub body: String,
    pub user: Option<Poster>,
    pub created_at: String,
    pub updated_at: String,
    pub html_url: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct LabelRow {
    pub name: String,
}

/// One issue from `GET repos/{o}/{r}/issues/{n}`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct IssueApi {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub user: Option<Poster>,
    pub state: String,
    pub labels: Vec<LabelRow>,
    pub assignees: Option<Vec<Poster>>,
    pub created_at: String,
    pub html_url: String,
}

fn login_of(p: Option<Poster>) -> t::ForgeUser {
    t::ForgeUser::new(p.map(|u| u.login).unwrap_or_default())
}

/// Issue (or pull request) comments as conversation entries, oldest first. Pure.
pub fn parse_comments(bytes: &[u8]) -> Result<Vec<t::TimelineItem>, GitError> {
    let rows: Vec<CommentRow> = parse("tea api comments", bytes)?;
    Ok(rows
        .into_iter()
        .map(|c| t::TimelineItem {
            id: c.id.to_string(),
            kind: t::TimelineKind::Comment,
            author: login_of(c.user),
            edited: !c.updated_at.is_empty() && c.updated_at != c.created_at,
            body: c.body,
            created_at: c.created_at,
            url: c.html_url,
        })
        .collect())
}

/// Submitted reviews as conversation entries (a pending one is left out). Pure.
pub fn review_items(reviews: Vec<Review>) -> Vec<t::TimelineItem> {
    reviews
        .into_iter()
        .filter(|r| r.state != "PENDING")
        .map(|r| t::TimelineItem {
            id: String::new(),
            kind: t::TimelineKind::Review(match r.state.as_str() {
                "APPROVED" => t::review::APPROVED.to_string(),
                "REQUEST_CHANGES" => t::review::CHANGES_REQUESTED.to_string(),
                "COMMENT" => t::review::COMMENTED.to_string(),
                other => other.to_lowercase(),
            }),
            author: login_of(r.user),
            body: r.body,
            created_at: r.submitted_at,
            edited: false,
            url: r.html_url,
        })
        .collect()
}

/// One issue with the comments read separately. Pure.
pub fn parse_issue(
    bytes: &[u8],
    comments: Vec<t::TimelineItem>,
) -> Result<t::IssueDetail, GitError> {
    let i: IssueApi = parse("tea api issue", bytes)?;
    Ok(t::IssueDetail {
        number: i.number,
        title: i.title,
        body: i.body,
        author: login_of(i.user),
        state: if i.state == "closed" {
            state::CLOSED
        } else {
            state::OPEN
        }
        .to_string(),
        labels: i.labels.into_iter().map(|l| l.name).collect(),
        assignees: i
            .assignees
            .unwrap_or_default()
            .into_iter()
            .map(|a| t::ForgeUser::new(a.login))
            .collect(),
        created_at: i.created_at,
        comments,
        url: i.html_url,
    })
}

/// The address of an issue the API just made. Pure.
pub fn parse_issue_url(bytes: &[u8]) -> String {
    serde_json::from_slice::<IssueApi>(bytes)
        .map(|i| i.html_url)
        .unwrap_or_default()
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Poster {
    pub login: String,
}

/// One comment from `GET .../reviews/{id}/comments`: `position` is the line in the new
/// version, 0 for a comment on the old side.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ReviewCommentRow {
    pub id: u64,
    pub body: String,
    pub user: Option<Poster>,
    pub path: String,
    pub position: u32,
    pub html_url: String,
    pub created_at: String,
}

pub fn parse_reviews(bytes: &[u8]) -> Result<Vec<Review>, GitError> {
    parse("tea api reviews", bytes)
}

/// A review's comments on lines. Gitea's API has no "answers this comment", so each is its
/// own; the app groups comments by file and line. Pure.
pub fn parse_review_comments(bytes: &[u8]) -> Result<Vec<t::ReviewComment>, GitError> {
    let rows: Vec<ReviewCommentRow> = parse("tea api review comments", bytes)?;
    Ok(rows
        .into_iter()
        .map(|c| t::ReviewComment {
            id: c.id,
            author: t::ForgeUser::new(c.user.map(|u| u.login).unwrap_or_default()),
            path: c.path,
            line: (c.position > 0).then_some(c.position),
            body: c.body,
            created_at: c.created_at,
            in_reply_to: None,
            url: c.html_url,
            thread: String::new(),
        })
        .collect())
}

/// A review holding one comment on line `c.line` of the new version, made against
/// `c.commit`. Pure.
/// One review with all its comments (D4): Gitea's event words, each comment on its new line.
pub fn review_json(r: &t::NewReview) -> String {
    let event = match r.verdict {
        Some(t::ReviewKind::Approve) => "APPROVED",
        Some(t::ReviewKind::RequestChanges) => "REQUEST_CHANGES",
        None => "COMMENT",
    };
    let comments: Vec<serde_json::Value> = r
        .comments
        .iter()
        .map(|c| {
            serde_json::json!({"path": c.path, "body": c.body, "new_position": c.line,
                "old_position": 0})
        })
        .collect();
    serde_json::json!({"event": event, "commit_id": r.commit, "body": r.body,
        "comments": comments})
    .to_string()
}

pub fn review_body(c: &t::NewReviewComment) -> String {
    serde_json::json!({
        "event": "COMMENT",
        "commit_id": c.commit,
        "body": "",
        "comments": [{"path": c.path, "body": c.body, "new_position": c.line, "old_position": 0}],
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_reviews_and_an_issue_read_as_a_conversation() {
        let c = parse_comments(
            br#"[{"id":7,"body":"hi","user":{"login":"ann"},"created_at":"2026-01-01T00:00:00Z",
            "updated_at":"2026-01-02T00:00:00Z","html_url":"u"}]"#,
        )
        .unwrap();
        assert_eq!(c[0].id, "7");
        assert!(c[0].edited);
        assert_eq!(c[0].author.login, "ann");
        let r: Vec<Review> = parse_reviews(
            br#"[{"id":1,"state":"APPROVED","body":"","user":{"login":"bo"}},
            {"id":2,"state":"PENDING"}]"#,
        )
        .unwrap();
        let r = review_items(r);
        assert_eq!(r.len(), 1);
        assert_eq!(
            r[0].kind,
            t::TimelineKind::Review(t::review::APPROVED.into())
        );
        let i = parse_issue(
            br#"{"number":4,"title":"T","body":"B","user":{"login":"ann"},"state":"closed",
            "labels":[{"name":"bug"}],"assignees":null,"html_url":"h"}"#,
            c,
        )
        .unwrap();
        assert_eq!(i.state, state::CLOSED);
        assert_eq!(i.labels, vec!["bug".to_string()]);
        assert_eq!(i.comments.len(), 1);
        assert_eq!(parse_issue_url(br#"{"html_url":"x"}"#), "x");
    }

    #[test]
    fn a_review_carries_gitea_event_words_and_new_positions() {
        let r = crate::forge::NewReview {
            verdict: Some(t::ReviewKind::Approve),
            body: "Looks good".into(),
            commit: "abc".into(),
            comments: vec![
                crate::forge::NewReviewComment {
                    path: "a.rs".into(),
                    start_line: 3,
                    line: 5,
                    body: "range".into(),
                    commit: "abc".into(),
                },
                crate::forge::NewReviewComment {
                    path: "b.rs".into(),
                    start_line: 7,
                    line: 7,
                    body: "one".into(),
                    commit: "abc".into(),
                },
            ],
        };
        let v: serde_json::Value = serde_json::from_str(&review_json(&r)).unwrap();
        assert_eq!(v["event"], "APPROVED");
        assert_eq!(v["comments"][1]["new_position"], 7);
        assert_eq!(v["comments"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn pulls_read_forks_ci_and_people() {
        let prs = parse_pulls(include_bytes!("fixtures/pulls_list.json")).unwrap();
        assert_eq!(prs.len(), 2, "the merged row is dropped");
        let a = &prs[0];
        assert_eq!((a.number, a.state.as_str()), (12, state::OPEN));
        assert_eq!(a.local_branch(), Some("feature/parser"));
        assert!(a.assigned_to("me-reviewer"));
        assert_eq!(a.checks(), CheckState::Pass);
        let b = &prs[1];
        assert!(b.from_fork);
        assert_eq!(b.head_branch, "fix");
        assert_eq!(b.checks(), CheckState::Fail);
        assert!(parse_pulls(b"").unwrap().is_empty());
        assert!(parse_pulls(b"nope").is_err());
        assert!(parse_pulls(br#"[{"index": "x"}]"#).is_err());
        let rows = parse_pull_rows(include_bytes!("fixtures/pulls_list.json")).unwrap();
        let d = rows[0].detail().unwrap();
        assert_eq!(d.body, "Reads the thing.");
        assert_eq!(d.labels, ["backend", "parser"]);
    }

    #[test]
    fn issues_releases_and_logins() {
        let i = parse_issues(include_bytes!("fixtures/issues_list.json")).unwrap();
        assert_eq!((i[0].number, i[0].labels[0].as_str()), (3, "bug"));
        let r = parse_releases(include_bytes!("fixtures/releases_list.json")).unwrap();
        assert_eq!(r[0].tag, "v1.2.0");
        assert!(!r[0].prerelease && r[1].prerelease);
        let l = parse_logins(include_bytes!("fixtures/login_list.json")).unwrap();
        assert_eq!(login_for(&l, "codeberg.org").unwrap().user, "me-reviewer");
        assert_eq!(login_for(&l, "GIT.corp.example").unwrap().name, "work");
        assert!(login_for(&l, "gitea.com").is_none());
        assert_eq!(
            parse_created_url(br#"{"index": 5, "url": "https://codeberg.org/o/r/pulls/5"}"#),
            "https://codeberg.org/o/r/pulls/5"
        );
        assert_eq!(parse_created_url(b"# Pull request opened"), "");
    }
}
