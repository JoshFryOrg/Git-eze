//! Pure conversions from Bitbucket Cloud API objects to the shared Forge types.
use crate::forge::types::*;
use serde_json::Value;
pub(super) fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().into()
}
pub(super) fn login(v: &Value) -> String {
    ["nickname", "username", "uuid", "display_name"]
        .into_iter()
        .find_map(|k| v[k].as_str().filter(|s| !s.is_empty()))
        .unwrap_or_default()
        .into()
}
fn user(v: &Value) -> ForgeUser {
    ForgeUser::new(login(v))
}
fn url(v: &Value) -> String {
    text(&v["links"]["html"], "href")
}
fn state(v: &Value) -> String {
    match v["state"].as_str().unwrap_or_default() {
        "MERGED" => state::MERGED,
        "OPEN" => state::OPEN,
        _ => state::CLOSED,
    }
    .into()
}
fn array(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn decision(v: &Value) -> String {
    let participants: Vec<_> = array(&v["participants"]).collect();
    if participants
        .iter()
        .any(|p| p["state"] == "changes_requested")
    {
        review::CHANGES_REQUESTED.into()
    } else if participants.iter().any(|p| p["approved"] == true) {
        review::APPROVED.into()
    } else {
        review::REVIEW_REQUIRED.into()
    }
}
fn reviewers(v: &Value) -> Vec<Reviewer> {
    array(&v["reviewers"])
        .map(|v| Reviewer {
            login: login(v),
            team: String::new(),
        })
        .collect()
}
fn fork(v: &Value) -> bool {
    v["source"]["repository"]["uuid"]
        .as_str()
        .zip(v["destination"]["repository"]["uuid"].as_str())
        .is_some_and(|(a, b)| a != b)
}
pub(super) fn change(v: &Value) -> ChangeRequest {
    ChangeRequest {
        number: v["id"].as_u64().unwrap_or_default(),
        title: text(v, "title"),
        author: user(&v["author"]),
        state: state(v),
        is_draft: v["draft"].as_bool().unwrap_or(false),
        review_decision: decision(v),
        review_requests: reviewers(v),
        head_branch: text(&v["source"]["branch"], "name"),
        head_sha: text(&v["source"]["commit"], "hash"),
        base_branch: text(&v["destination"]["branch"], "name"),
        from_fork: fork(v),
        url: url(v),
        updated_at: text(v, "updated_on"),
        ..Default::default()
    }
}
pub(super) fn detail(v: &Value) -> ChangeRequestDetail {
    let c = change(v);
    ChangeRequestDetail {
        number: c.number,
        title: c.title,
        body: text(v, "description"),
        author: c.author,
        state: c.state,
        is_draft: c.is_draft,
        review_decision: c.review_decision,
        review_requests: c.review_requests,
        reviews: array(&v["participants"])
            .filter(|p| p["role"] == "REVIEWER")
            .map(|p| Review {
                author: user(&p["user"]),
                state: if p["state"] == "changes_requested" {
                    review::CHANGES_REQUESTED
                } else if p["approved"] == true {
                    review::APPROVED
                } else {
                    review::REVIEW_REQUIRED
                }
                .into(),
            })
            .collect(),
        head_branch: c.head_branch,
        head_sha: c.head_sha,
        base_branch: c.base_branch,
        base_sha: text(&v["destination"]["commit"], "hash"),
        from_fork: c.from_fork,
        url: c.url,
        ..Default::default()
    }
}
pub(super) fn commit(v: &Value) -> ChangeCommit {
    ChangeCommit {
        id: text(v, "hash"),
        subject: text(v, "message").lines().next().unwrap_or_default().into(),
        body: crate::forge::message_body(&text(v, "message")),
        date: text(v, "date"),
        authors: vec![CommitAuthor {
            login: login(&v["author"]["user"]),
            name: text(&v["author"], "raw"),
            ..Default::default()
        }],
    }
}
pub(super) fn file(v: &Value) -> ChangeFile {
    ChangeFile {
        path: v["new"]["path"]
            .as_str()
            .or(v["old"]["path"].as_str())
            .unwrap_or_default()
            .into(),
        additions: v["lines_added"].as_u64().unwrap_or_default(),
        deletions: v["lines_removed"].as_u64().unwrap_or_default(),
    }
}
pub(super) fn check(v: &Value) -> Check {
    Check {
        name: text(v, "name"),
        description: text(v, "description"),
        link: text(v, "url"),
        state: match v["state"].as_str().unwrap_or_default() {
            "SUCCESSFUL" => CheckState::Pass,
            "FAILED" | "ERROR" => CheckState::Fail,
            "INPROGRESS" => CheckState::Pending,
            "STOPPED" => CheckState::Neutral,
            _ => CheckState::None,
        },
        ..Default::default()
    }
}
