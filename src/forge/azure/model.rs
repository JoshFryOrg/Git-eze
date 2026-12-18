//! Pure parsers for `az`'s JSON (Azure DevOps REST objects), converted into the neutral types.
//! The fixtures in `fixtures/` are written from Microsoft's REST API reference (Git pull
//! requests, policy evaluations, builds, work items) and trimmed to the fields read here.

use serde::Deserialize;

use super::args::AzRepo;
use crate::forge::types::{self as t, CheckState, review, state};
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

fn parse_object<T: for<'de> Deserialize<'de>>(
    what: &'static str,
    bytes: &[u8],
) -> Result<T, GitError> {
    serde_json::from_slice(bytes).map_err(|e| GitError::Parse {
        what,
        detail: e.to_string(),
    })
}

/// `refs/heads/main` -> `main`.
pub fn short_ref(r: &str) -> String {
    r.strip_prefix("refs/heads/").unwrap_or(r).to_string()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Identity {
    pub display_name: String,
    pub unique_name: String,
    pub is_container: bool,
}

impl Identity {
    fn login(&self) -> String {
        if self.unique_name.is_empty() {
            self.display_name.clone()
        } else {
            self.unique_name.clone()
        }
    }
}

/// A reviewer and their vote: 10 approved, 5 approved with suggestions, 0 none, -5 waiting for
/// the author, -10 rejected.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Reviewer {
    pub display_name: String,
    pub unique_name: String,
    pub vote: i32,
    pub is_required: bool,
    pub is_container: bool,
}

/// The neutral review word for one vote; empty for no vote.
pub fn vote_word(vote: i32) -> &'static str {
    match vote {
        v if v >= 5 => review::APPROVED,
        v if v <= -5 => review::CHANGES_REQUESTED,
        _ => "",
    }
}

/// The pull request's review decision from its votes: any "waiting" or "rejected" wins, then a
/// required reviewer who has not voted, then approval.
pub fn decision(reviewers: &[Reviewer]) -> String {
    if reviewers.iter().any(|r| r.vote <= -5) {
        review::CHANGES_REQUESTED
    } else if reviewers.iter().any(|r| r.is_required && r.vote < 5) {
        review::REVIEW_REQUIRED
    } else if reviewers.iter().any(|r| r.vote >= 5) {
        review::APPROVED
    } else if reviewers.is_empty() {
        ""
    } else {
        review::REVIEW_REQUIRED
    }
    .to_string()
}

fn requested(reviewers: &[Reviewer]) -> Vec<t::Reviewer> {
    reviewers
        .iter()
        .filter(|r| r.vote == 0)
        .map(|r| {
            if r.is_container {
                t::Reviewer {
                    login: String::new(),
                    team: r.display_name.clone(),
                }
            } else {
                t::Reviewer {
                    login: r.unique_name.clone(),
                    team: String::new(),
                }
            }
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CommitRef {
    pub commit_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Label {
    pub name: String,
}

/// One pull request, from `az repos pr list` / `az repos pr show`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PullRequest {
    pub pull_request_id: u64,
    pub title: String,
    pub description: Option<String>,
    /// `active`, `completed` or `abandoned`.
    pub status: String,
    pub is_draft: bool,
    pub created_by: Identity,
    pub creation_date: String,
    pub reviewers: Vec<Reviewer>,
    pub source_ref_name: String,
    pub target_ref_name: String,
    pub last_merge_source_commit: Option<CommitRef>,
    pub last_merge_target_commit: Option<CommitRef>,
    /// Present when the source branch is in a fork.
    pub fork_source: Option<serde_json::Value>,
    pub labels: Option<Vec<Label>>,
    /// `succeeded`, `conflicts`, `queued`, ...
    pub merge_status: String,
}

fn pr_state(s: &str) -> String {
    match s {
        "completed" => state::MERGED,
        "abandoned" => state::CLOSED,
        _ => state::OPEN,
    }
    .to_string()
}

impl PullRequest {
    fn head_sha(&self) -> String {
        self.last_merge_source_commit
            .as_ref()
            .map(|c| c.commit_id.clone())
            .unwrap_or_default()
    }

    pub fn neutral(self, r: &AzRepo) -> t::ChangeRequest {
        t::ChangeRequest {
            number: self.pull_request_id,
            url: r.pr_web_url(self.pull_request_id),
            title: self.title.clone(),
            author: t::ForgeUser::new(self.created_by.login()),
            assignees: Vec::new(),
            state: pr_state(&self.status),
            is_draft: self.is_draft,
            review_decision: decision(&self.reviewers),
            review_requests: requested(&self.reviewers),
            // The list carries no policy results; the checks read them.
            checks_state: CheckState::None,
            head_branch: short_ref(&self.source_ref_name),
            head_sha: self.head_sha(),
            base_branch: short_ref(&self.target_ref_name),
            from_fork: self.fork_source.is_some(),
            updated_at: self.creation_date,
        }
    }
}

pub fn parse_pr_list(bytes: &[u8], r: &AzRepo) -> Result<Vec<t::ChangeRequest>, GitError> {
    let list: Vec<PullRequest> = parse("az repos pr list", bytes)?;
    Ok(list.into_iter().map(|p| p.neutral(r)).collect())
}

pub fn parse_pr_show(bytes: &[u8]) -> Result<PullRequest, GitError> {
    parse_object("az repos pr show", bytes)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct GitUser {
    pub name: String,
    pub email: String,
    pub date: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Commit {
    pub commit_id: String,
    pub comment: String,
    pub author: GitUser,
}

/// `az devops invoke` answers `{ "count": n, "value": [...] }`.
#[derive(Deserialize)]
struct Wrapped<T> {
    #[serde(default = "Vec::new")]
    value: Vec<T>,
}

pub fn parse_commits(bytes: &[u8]) -> Result<Vec<Commit>, GitError> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(Vec::new());
    }
    let w: Wrapped<Commit> = parse_object("az devops invoke pullRequestCommits", bytes)?;
    Ok(w.value)
}

/// One pull request in full: `pr show` and its commits.
pub fn detail(p: PullRequest, commits: Vec<Commit>, r: &AzRepo) -> t::ChangeRequestDetail {
    t::ChangeRequestDetail {
        assignees: Vec::new(),
        number: p.pull_request_id,
        title: p.title.clone(),
        body: p.description.clone().unwrap_or_default(),
        author: t::ForgeUser::new(p.created_by.login()),
        state: pr_state(&p.status),
        is_draft: p.is_draft,
        review_decision: decision(&p.reviewers),
        review_requests: requested(&p.reviewers),
        reviews: p
            .reviewers
            .iter()
            .filter(|x| !vote_word(x.vote).is_empty())
            .map(|x| t::Review {
                author: t::ForgeUser::new(x.unique_name.clone()),
                state: vote_word(x.vote).into(),
            })
            .collect(),
        labels: p
            .labels
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|l| l.name)
            .collect(),
        commits: commits
            .into_iter()
            .map(|c| t::ChangeCommit {
                subject: c.comment.lines().next().unwrap_or_default().to_string(),
                body: t::message_body(&c.comment),
                id: c.commit_id,
                authors: vec![t::CommitAuthor {
                    login: String::new(),
                    name: c.author.name,
                    email: c.author.email,
                }],
                date: c.author.date,
            })
            .collect(),
        // File counts are not in az's answers; the view reads files from git.
        files: Vec::new(),
        head_branch: short_ref(&p.source_ref_name),
        head_sha: p.head_sha(),
        base_branch: short_ref(&p.target_ref_name),
        base_sha: p
            .last_merge_target_commit
            .as_ref()
            .map(|c| c.commit_id.clone())
            .unwrap_or_default(),
        from_fork: p.fork_source.is_some(),
        mergeable: p.merge_status.clone(),
        url: r.pr_web_url(p.pull_request_id),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PolicyType {
    pub display_name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PolicyConfig {
    #[serde(rename = "type")]
    pub kind: PolicyType,
    pub is_blocking: bool,
    pub settings: serde_json::Value,
}

/// One policy evaluation of a pull request (`az repos pr policy list`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Evaluation {
    pub configuration: PolicyConfig,
    /// `approved`, `rejected`, `running`, `queued`, `notApplicable`, `broken`.
    pub status: String,
    pub context: serde_json::Value,
}

/// A policy evaluation's status as one check state.
pub fn policy_state(status: &str) -> CheckState {
    match status {
        "approved" => CheckState::Pass,
        "rejected" | "broken" => CheckState::Fail,
        "running" | "queued" => CheckState::Pending,
        "notApplicable" => CheckState::Neutral,
        _ => CheckState::None,
    }
}

/// A pull request's policies (builds, reviewer counts, linked work items, ...) as checks.
pub fn parse_policies(bytes: &[u8], r: &AzRepo) -> Result<Vec<t::Check>, GitError> {
    let list: Vec<Evaluation> = parse("az repos pr policy list", bytes)?;
    Ok(list
        .into_iter()
        .map(|e| {
            let shown = e
                .configuration
                .settings
                .get("displayName")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let build = e.context.get("buildId").and_then(|v| v.as_u64());
            t::Check {
                name: shown.unwrap_or_else(|| e.configuration.kind.display_name.clone()),
                pipeline: e.configuration.kind.display_name,
                state: policy_state(&e.status),
                link: build.map(|b| r.build_web_url(b)).unwrap_or_default(),
                description: e.status,
            }
        })
        .collect())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Definition {
    pub id: u64,
    pub name: String,
}

/// One pipeline run (a build), from `az pipelines runs list`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Build {
    pub id: u64,
    pub build_number: String,
    /// `notStarted`, `inProgress`, `completed`, ...
    pub status: String,
    /// `succeeded`, `partiallySucceeded`, `failed`, `canceled` (when completed).
    pub result: Option<String>,
    pub source_branch: String,
    pub source_version: String,
    pub definition: Definition,
}

/// A run's status and result as one check state.
pub fn build_state(status: &str, result: Option<&str>) -> CheckState {
    match (status, result) {
        ("completed", Some("succeeded")) => CheckState::Pass,
        ("completed", Some("failed" | "canceled" | "partiallySucceeded")) => CheckState::Fail,
        ("completed", _) => CheckState::Neutral,
        ("", _) => CheckState::None,
        _ => CheckState::Pending,
    }
}

/// The newest run of each pipeline for commit `head` (az lists newest first).
pub fn parse_runs(bytes: &[u8], head: &str, r: &AzRepo) -> Result<Vec<t::CheckRun>, GitError> {
    let list: Vec<Build> = parse("az pipelines runs list", bytes)?;
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for b in list.into_iter().filter(|b| b.source_version == head) {
        if seen.contains(&b.definition.id) {
            continue;
        }
        seen.push(b.definition.id);
        out.push(t::CheckRun {
            id: b.id,
            url: r.build_web_url(b.id),
            state: build_state(&b.status, b.result.as_deref()),
            pipeline: b.definition.name,
            title: b.build_number,
            branch: short_ref(&b.source_branch),
            head_sha: b.source_version,
            attempt: 1,
        });
    }
    Ok(out)
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct WorkItem {
    pub id: u64,
    pub fields: serde_json::Map<String, serde_json::Value>,
}

impl WorkItem {
    fn text(&self, k: &str) -> String {
        self.fields
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    }
}

/// Open work items (`az boards query`) as issues; their tags (`a; b`) are the labels and the
/// work item type comes first.
pub fn parse_work_items(bytes: &[u8], r: &AzRepo) -> Result<Vec<t::Issue>, GitError> {
    let list: Vec<WorkItem> = parse("az boards query", bytes)?;
    Ok(list
        .into_iter()
        .map(|w| {
            let author = w
                .fields
                .get("System.CreatedBy")
                .map(|v| match v {
                    serde_json::Value::String(s) => s.clone(),
                    other => other
                        .get("uniqueName")
                        .and_then(|u| u.as_str())
                        .unwrap_or_default()
                        .to_string(),
                })
                .unwrap_or_default();
            let mut labels: Vec<String> = Vec::new();
            let kind = w.text("System.WorkItemType");
            if !kind.is_empty() {
                labels.push(kind);
            }
            labels.extend(
                w.text("System.Tags")
                    .split(';')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty()),
            );
            t::Issue {
                number: w.id,
                title: w.text("System.Title"),
                author: t::ForgeUser::new(author),
                labels,
                url: r.work_item_url(w.id),
                updated_at: w.text("System.ChangedDate"),
                parent: None,
                assignees: Vec::new(),
            }
        })
        .collect())
}

pub fn parse_default_branch(bytes: &[u8]) -> Result<String, GitError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Repo {
        default_branch: String,
    }
    let p: Repo = parse_object("az repos show", bytes)?;
    Ok(short_ref(&p.default_branch))
}

/// Who `connectionData` says is signed in: the account (an email) or the display name. An
/// anonymous answer (no account, no name) is no one.
pub fn parse_connection(bytes: &[u8]) -> Result<String, GitError> {
    let v: serde_json::Value = parse_object("az devops connectionData", bytes)?;
    let user = &v["authenticatedUser"];
    let account = user["properties"]["Account"]["$value"]
        .as_str()
        .unwrap_or_default();
    let name = user["providerDisplayName"].as_str().unwrap_or_default();
    let login = if account.is_empty() { name } else { account };
    if login.is_empty() || login.eq_ignore_ascii_case("anonymous") {
        return Err(GitError::Parse {
            what: "az devops connectionData",
            detail: "no signed-in user".into(),
        });
    }
    Ok(login.to_string())
}

/// The JSON body that opens a pull request (`pullRequests` POST): user text lives only here.
pub fn create_body(new: &t::NewChangeRequest) -> String {
    let refname = |b: &str| {
        if b.starts_with("refs/") {
            b.to_string()
        } else {
            format!("refs/heads/{b}")
        }
    };
    serde_json::json!({
        "sourceRefName": refname(&new.head),
        "targetRefName": refname(&new.base),
        "title": new.title,
        "description": new.body,
        "isDraft": new.draft,
        "labels": new.labels.iter().map(|l| serde_json::json!({"name": l})).collect::<Vec<_>>(),
    })
    .to_string()
}

/// The JSON body of a new comment thread.
pub fn comment_body(text: &str) -> String {
    serde_json::json!({
        "comments": [{"parentCommentId": 0, "content": text, "commentType": 1}],
        "status": 1,
    })
    .to_string()
}

/// One comment thread from `pullRequestThreads` (N3a).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Thread {
    pub id: u64,
    pub thread_context: Option<ThreadContext>,
    pub comments: Vec<ThreadComment>,
    pub is_deleted: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ThreadContext {
    pub file_path: String,
    pub right_file_start: Option<FilePosition>,
    pub right_file_end: Option<FilePosition>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct FilePosition {
    pub line: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ThreadComment {
    pub id: u64,
    pub parent_comment_id: u64,
    pub author: Option<Identity>,
    pub content: String,
    pub published_date: String,
    pub comment_type: String,
    pub is_deleted: bool,
}

/// A comment's id across threads: Azure DevOps numbers comments 1, 2, ... inside each thread,
/// so the thread id goes in the high bits. Pure.
pub fn comment_key(thread: u64, comment: u64) -> u64 {
    (thread << 16) | (comment & 0xFFFF)
}

/// The comments on lines: every live thread on a file line (its `threadContext`), system
/// comments left out; an answer points at its parent's key. Pure.
pub fn parse_threads(bytes: &[u8], r: &AzRepo, pr: u64) -> Result<Vec<t::ReviewComment>, GitError> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(Vec::new());
    }
    let w: Wrapped<Thread> = parse_object("az devops invoke pullRequestThreads", bytes)?;
    let mut out = Vec::new();
    for th in w.value.into_iter().filter(|t| !t.is_deleted) {
        let Some(ctx) = th.thread_context else {
            continue;
        };
        let line = ctx
            .right_file_end
            .or(ctx.right_file_start)
            .map(|p| p.line)
            .filter(|l| *l > 0);
        let path = ctx.file_path.trim_start_matches('/').to_string();
        for c in th
            .comments
            .iter()
            .filter(|c| !c.is_deleted && c.comment_type != "system")
        {
            out.push(t::ReviewComment {
                id: comment_key(th.id, c.id),
                author: t::ForgeUser::new(c.author.clone().unwrap_or_default().login()),
                path: path.clone(),
                line,
                body: c.content.clone(),
                created_at: c.published_date.clone(),
                in_reply_to: (c.parent_comment_id != 0)
                    .then(|| comment_key(th.id, c.parent_comment_id)),
                url: format!("{}?discussionId={}", r.pr_web_url(pr), th.id),
                thread: th.id.to_string(),
            });
        }
    }
    Ok(out)
}

/// A new thread on lines `c.start_line..=c.line` of the new version. Pure.
pub fn line_thread_body(c: &t::NewReviewComment) -> String {
    let start = if c.start_line == 0 || c.start_line > c.line {
        c.line
    } else {
        c.start_line
    };
    serde_json::json!({
        "comments": [{"parentCommentId": 0, "content": c.body, "commentType": 1}],
        "status": 1,
        "threadContext": {
            "filePath": format!("/{}", c.path.trim_start_matches('/')),
            "rightFileStart": {"line": start, "offset": 1},
            "rightFileEnd": {"line": c.line, "offset": 1},
        },
    })
    .to_string()
}

/// An answer in a thread, under comment `parent` (its number inside the thread). Pure.
pub fn reply_body(text: &str, parent: u64) -> String {
    serde_json::json!({"content": text, "parentCommentId": parent, "commentType": 1}).to_string()
}

/// The pull request id in the `pullRequests` POST answer.
pub fn parse_created(bytes: &[u8]) -> Option<u64> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    v["pullRequestId"].as_u64()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r() -> AzRepo {
        AzRepo::new(Some("dev.azure.com"), "contoso/Web/app").unwrap()
    }

    #[test]
    fn pull_requests_read_votes_drafts_and_forks() {
        let prs = parse_pr_list(include_bytes!("fixtures/pr_list.json"), &r()).unwrap();
        assert_eq!(prs.len(), 2);
        let a = &prs[0];
        assert_eq!((a.number, a.state.as_str()), (12, state::OPEN));
        assert_eq!(a.head_branch, "feature/login");
        assert_eq!(a.base_branch, "main");
        assert_eq!(a.review_decision, review::REVIEW_REQUIRED);
        assert!(a.wants_review_from("me@contoso.com"));
        assert_eq!(
            a.url,
            "https://dev.azure.com/contoso/Web/_git/app/pullrequest/12"
        );
        let b = &prs[1];
        assert!(b.is_draft && b.from_fork);
        assert_eq!(b.review_decision, review::CHANGES_REQUESTED);
        assert!(
            b.review_requests
                .iter()
                .any(|x| x.team == "[Web]\\Web Team")
        );
        assert!(parse_pr_list(b"", &r()).unwrap().is_empty());
        assert!(parse_pr_list(b"nope", &r()).is_err());
    }

    #[test]
    fn the_detail_joins_show_and_commits() {
        let p = parse_pr_show(include_bytes!("fixtures/pr_show.json")).unwrap();
        let c = parse_commits(include_bytes!("fixtures/commits.json")).unwrap();
        let d = detail(p, c, &r());
        assert_eq!(d.review_decision, review::APPROVED);
        assert_eq!(d.reviews[0].state, review::APPROVED);
        assert!(d.body.starts_with("Adds sign-in"));
        assert_eq!(d.labels, ["auth"]);
        assert_eq!(d.commits[0].subject, "Add the login form");
        assert!(d.head_sha.starts_with("aaaa") && d.base_sha.starts_with("bbbb"));
        assert_eq!(d.mergeable, "succeeded");
        assert_eq!(vote_word(-10), review::CHANGES_REQUESTED);
        assert_eq!(vote_word(0), "");
        assert!(parse_commits(b"").unwrap().is_empty());
    }

    #[test]
    fn policies_and_runs_are_checks() {
        let c = parse_policies(include_bytes!("fixtures/policies.json"), &r()).unwrap();
        let states: Vec<_> = c.iter().map(|x| x.state).collect();
        assert_eq!(
            states,
            [CheckState::Fail, CheckState::Pass, CheckState::Pending]
        );
        assert_eq!(c[0].name, "CI build");
        assert_eq!(
            c[0].link,
            "https://dev.azure.com/contoso/Web/_build/results?buildId=901"
        );
        assert_eq!(c[1].name, "Minimum number of reviewers");
        let head = "aaaa000000000000000000000000000000000000";
        let runs = parse_runs(include_bytes!("fixtures/runs.json"), head, &r()).unwrap();
        assert_eq!(runs.len(), 2, "the newest run per pipeline");
        assert_eq!((runs[0].id, runs[0].state), (903, CheckState::Pending));
        assert_eq!(runs[1].state, CheckState::Fail);
        assert_eq!(
            build_state("completed", Some("succeeded")),
            CheckState::Pass
        );
    }

    #[test]
    fn work_items_repo_and_connection() {
        let i = parse_work_items(include_bytes!("fixtures/work_items.json"), &r()).unwrap();
        assert_eq!(i.len(), 2);
        assert_eq!(
            (i[0].number, i[0].title.as_str()),
            (42, "Login fails on Safari")
        );
        assert_eq!(i[0].labels, ["Bug", "auth", "web"]);
        assert_eq!(i[0].author.login, "carol@contoso.com");
        assert_eq!(
            i[0].url,
            "https://dev.azure.com/contoso/Web/_workitems/edit/42"
        );
        assert_eq!(
            parse_default_branch(include_bytes!("fixtures/repo.json")).unwrap(),
            "main"
        );
        assert_eq!(
            parse_connection(include_bytes!("fixtures/connection.json")).unwrap(),
            "me@contoso.com"
        );
        assert!(parse_connection(br#"{"authenticatedUser":{}}"#).is_err());
    }

    #[test]
    fn bodies_hold_the_user_text_as_json() {
        let b = create_body(&t::NewChangeRequest {
            head: "feat".into(),
            base: "main".into(),
            title: "Add \"it\"".into(),
            body: "line 1\nline 2".into(),
            draft: true,
            ..Default::default()
        });
        let v: serde_json::Value = serde_json::from_str(&b).unwrap();
        assert_eq!(v["sourceRefName"], "refs/heads/feat");
        assert_eq!(v["title"], "Add \"it\"");
        assert_eq!(v["isDraft"], true);
        let c: serde_json::Value = serde_json::from_str(&comment_body("hi")).unwrap();
        assert_eq!(c["comments"][0]["content"], "hi");
        assert_eq!(parse_created(br#"{"pullRequestId": 77}"#), Some(77));
    }
}
