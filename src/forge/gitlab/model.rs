//! Pure parsers for glab's JSON (GitLab's REST API objects, which `--output json` and `glab api`
//! both print), converted into the neutral types. The fixtures in `fixtures/` are written from
//! GitLab's REST API documentation and trimmed to the fields read here; nothing calls GitLab.

use serde::Deserialize;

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

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct User {
    pub username: String,
}

impl From<User> for t::ForgeUser {
    fn from(u: User) -> Self {
        t::ForgeUser { login: u.username }
    }
}

/// A pipeline's or job's status, as one check state.
pub fn status_state(status: &str) -> CheckState {
    match status {
        "success" => CheckState::Pass,
        "failed" | "canceled" | "canceling" => CheckState::Fail,
        "skipped" | "manual" => CheckState::Neutral,
        "" => CheckState::None,
        _ => CheckState::Pending, // created, pending, running, preparing, scheduled, ...
    }
}

fn cr_state(s: &str) -> String {
    match s {
        "opened" => state::OPEN,
        "merged" => state::MERGED,
        _ => state::CLOSED, // closed, locked
    }
    .to_string()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PipelineRef {
    pub id: u64,
    pub status: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct DiffRefs {
    pub base_sha: String,
    pub head_sha: String,
    pub start_sha: String,
}

/// One thread from `GET .../merge_requests/:iid/discussions` (N3a).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Discussion {
    pub id: String,
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Note {
    pub id: u64,
    /// `DiffNote` for a comment on a line; `DiscussionNote` or none otherwise.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub author: Option<Author>,
    pub body: String,
    pub created_at: String,
    pub system: bool,
    pub position: Option<Position>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Author {
    pub username: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Position {
    pub new_path: Option<String>,
    pub old_path: Option<String>,
    pub new_line: Option<u32>,
}

/// The comments on lines: every thread whose first note is a `DiffNote`, its later notes
/// answers to the first; `glab api --paginate` prints one array per page. Pure.
pub fn parse_discussions(bytes: &[u8], web_url: &str) -> Result<Vec<t::ReviewComment>, GitError> {
    let mut out = Vec::new();
    for page in serde_json::Deserializer::from_slice(bytes).into_iter::<Vec<Discussion>>() {
        let page = page.map_err(|e| GitError::Parse {
            what: "glab api discussions",
            detail: e.to_string(),
        })?;
        for d in page {
            let Some(first) = d.notes.first() else {
                continue;
            };
            if first.kind.as_deref() != Some("DiffNote") {
                continue;
            }
            let pos = first.position.clone().unwrap_or_default();
            let path = pos.new_path.or(pos.old_path).unwrap_or_default();
            let root = first.id;
            for n in d.notes.iter().filter(|n| !n.system) {
                out.push(t::ReviewComment {
                    id: n.id,
                    author: t::ForgeUser::new(
                        n.author
                            .as_ref()
                            .map(|a| a.username.clone())
                            .unwrap_or_default(),
                    ),
                    path: path.clone(),
                    line: pos.new_line,
                    body: n.body.clone(),
                    created_at: n.created_at.clone(),
                    in_reply_to: (n.id != root).then_some(root),
                    url: if web_url.is_empty() {
                        String::new()
                    } else {
                        format!("{web_url}#note_{}", n.id)
                    },
                    thread: d.id.clone(),
                });
            }
        }
    }
    Ok(out)
}

/// The JSON body of a new comment on line `c.line` of the new version (GitLab's `position`
/// takes one line). Pure.
pub fn new_diff_note(c: &t::NewReviewComment, refs: &DiffRefs) -> String {
    serde_json::json!({
        "body": c.body,
        "position": {
            "position_type": "text",
            "base_sha": refs.base_sha,
            "start_sha": refs.start_sha,
            "head_sha": if c.commit.is_empty() { &refs.head_sha } else { &c.commit },
            "new_path": c.path,
            "old_path": c.path,
            "new_line": c.line,
        }
    })
    .to_string()
}

/// A draft note on a line: as [`new_diff_note`], with GitLab's `note` field for the text.
pub fn new_draft_note(c: &t::NewReviewComment, refs: &DiffRefs) -> String {
    let mut v: serde_json::Value =
        serde_json::from_str(&new_diff_note(c, refs)).unwrap_or_default();
    if let Some(o) = v.as_object_mut()
        && let Some(body) = o.remove("body")
    {
        o.insert("note".into(), body);
    }
    v.to_string()
}

/// Every page of a paginated `glab api` list (one JSON array per page), as one list.
fn pages<T: for<'de> Deserialize<'de>>(
    what: &'static str,
    bytes: &[u8],
) -> Result<Vec<T>, GitError> {
    let mut out = Vec::new();
    for page in serde_json::Deserializer::from_slice(bytes).into_iter::<Vec<T>>() {
        out.extend(page.map_err(|e| GitError::Parse {
            what,
            detail: e.to_string(),
        })?);
    }
    Ok(out)
}

/// A pipeline's jobs, from `args::pipeline_jobs_all`.
pub fn parse_run_jobs(bytes: &[u8]) -> Result<Vec<t::RunJob>, GitError> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Job {
        id: u64,
        name: String,
        stage: String,
        status: String,
        web_url: String,
    }
    Ok(pages::<Job>("glab api jobs", bytes)?
        .into_iter()
        .map(|j| t::RunJob {
            id: j.id,
            name: j.name,
            stage: j.stage,
            state: status_state(&j.status),
            url: j.web_url,
        })
        .collect())
}

/// The project's labels, from `args::label_list`.
pub fn parse_labels(bytes: &[u8]) -> Result<Vec<t::LabelInfo>, GitError> {
    #[derive(Deserialize)]
    struct L {
        name: String,
        #[serde(default)]
        color: String,
    }
    Ok(pages::<L>("glab api labels", bytes)?
        .into_iter()
        .map(|l| t::LabelInfo {
            name: l.name,
            color: l.color.trim_start_matches('#').to_string(),
        })
        .collect())
}

/// The project's members, from `args::members`.
pub fn parse_members(bytes: &[u8]) -> Result<Vec<t::ForgeUser>, GitError> {
    Ok(pages::<User>("glab api members", bytes)?
        .into_iter()
        .map(Into::into)
        .collect())
}

/// One merge request, from `glab mr list` / `glab mr view --output json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct MergeRequest {
    pub iid: u64,
    pub title: String,
    pub description: Option<String>,
    pub state: String,
    pub draft: bool,
    pub work_in_progress: bool,
    pub author: User,
    pub assignees: Vec<User>,
    pub reviewers: Vec<User>,
    pub source_branch: String,
    pub target_branch: String,
    pub sha: String,
    pub source_project_id: u64,
    pub target_project_id: u64,
    pub labels: Vec<String>,
    pub head_pipeline: Option<PipelineRef>,
    pub diff_refs: Option<DiffRefs>,
    pub detailed_merge_status: String,
    pub web_url: String,
    pub updated_at: String,
}

impl MergeRequest {
    fn is_fork(&self) -> bool {
        self.source_project_id != 0 && self.source_project_id != self.target_project_id
    }

    fn checks(&self) -> CheckState {
        self.head_pipeline
            .as_ref()
            .map_or(CheckState::None, |p| status_state(&p.status))
    }
}

fn reviewers(v: Vec<User>) -> Vec<t::Reviewer> {
    v.into_iter()
        .map(|u| t::Reviewer {
            login: u.username,
            team: String::new(),
        })
        .collect()
}

impl From<MergeRequest> for t::ChangeRequest {
    fn from(m: MergeRequest) -> Self {
        t::ChangeRequest {
            checks_state: m.checks(),
            from_fork: m.is_fork(),
            number: m.iid,
            title: m.title,
            author: m.author.into(),
            assignees: m.assignees.into_iter().map(Into::into).collect(),
            state: cr_state(&m.state),
            is_draft: m.draft || m.work_in_progress,
            // The list carries no approvals; the detail reads them.
            review_decision: String::new(),
            review_requests: reviewers(m.reviewers),
            head_branch: m.source_branch,
            head_sha: m.sha,
            base_branch: m.target_branch,
            url: m.web_url,
            updated_at: m.updated_at,
        }
    }
}

pub fn parse_mr_list(bytes: &[u8]) -> Result<Vec<t::ChangeRequest>, GitError> {
    let list: Vec<MergeRequest> = parse("glab mr list", bytes)?;
    Ok(list.into_iter().map(Into::into).collect())
}

pub fn parse_mr_view(bytes: &[u8]) -> Result<MergeRequest, GitError> {
    parse_object("glab mr view", bytes)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ApprovedBy {
    pub user: User,
}

/// `merge_requests/:iid/approvals`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Approvals {
    pub approved: bool,
    pub approvals_left: u32,
    pub approved_by: Vec<ApprovedBy>,
}

impl Approvals {
    /// The neutral review decision.
    pub fn decision(&self) -> String {
        if self.approved && self.approvals_left == 0 {
            review::APPROVED
        } else if self.approvals_left > 0 {
            review::REVIEW_REQUIRED
        } else {
            ""
        }
        .to_string()
    }
}

pub fn parse_approvals(bytes: &[u8]) -> Result<Approvals, GitError> {
    parse_object("glab api approvals", bytes)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Commit {
    pub id: String,
    pub title: String,
    pub message: String,
    pub author_name: String,
    pub author_email: String,
    pub authored_date: String,
}

pub fn parse_commits(bytes: &[u8]) -> Result<Vec<Commit>, GitError> {
    parse("glab api commits", bytes)
}

/// One merge request in full: the view, its approvals and its commits.
pub fn detail(m: MergeRequest, a: &Approvals, commits: Vec<Commit>) -> t::ChangeRequestDetail {
    let (base_sha, head_sha) = m
        .diff_refs
        .clone()
        .map_or((String::new(), m.sha.clone()), |d| (d.base_sha, d.head_sha));
    let approvers: Vec<String> = a
        .approved_by
        .iter()
        .map(|b| b.user.username.clone())
        .collect();
    t::ChangeRequestDetail {
        number: m.iid,
        title: m.title.clone(),
        body: m.description.clone().unwrap_or_default(),
        author: m.author.clone().into(),
        state: cr_state(&m.state),
        is_draft: m.draft || m.work_in_progress,
        review_decision: a.decision(),
        assignees: m.assignees.iter().cloned().map(Into::into).collect(),
        // Asked reviewers who have not approved yet.
        review_requests: reviewers(
            m.reviewers
                .iter()
                .filter(|r| !approvers.contains(&r.username))
                .cloned()
                .collect(),
        ),
        reviews: approvers
            .into_iter()
            .map(|login| t::Review {
                author: t::ForgeUser { login },
                state: review::APPROVED.into(),
            })
            .collect(),
        labels: m.labels.clone(),
        commits: commits
            .into_iter()
            .map(|c| t::ChangeCommit {
                id: c.id,
                body: t::message_body(&c.message),
                subject: c.title,
                authors: vec![t::CommitAuthor {
                    login: String::new(),
                    name: c.author_name,
                    email: c.author_email,
                }],
                date: c.authored_date,
            })
            .collect(),
        // GitLab's diff API gives patches, not counts; the view reads files from git.
        files: Vec::new(),
        head_branch: m.source_branch.clone(),
        head_sha,
        base_branch: m.target_branch.clone(),
        base_sha,
        from_fork: m.is_fork(),
        mergeable: m.detailed_merge_status.clone(),
        url: m.web_url.clone(),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Job {
    pub id: u64,
    pub name: String,
    pub stage: String,
    pub status: String,
    pub web_url: String,
}

/// A pipeline's jobs as checks.
pub fn parse_jobs(bytes: &[u8]) -> Result<Vec<t::Check>, GitError> {
    let jobs: Vec<Job> = parse("glab api jobs", bytes)?;
    Ok(jobs
        .into_iter()
        .map(|j| t::Check {
            state: status_state(&j.status),
            description: j.status,
            name: j.name,
            pipeline: j.stage,
            link: j.web_url,
        })
        .collect())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Pipeline {
    pub id: u64,
    pub status: String,
    pub source: String,
    #[serde(rename = "ref")]
    pub git_ref: String,
    pub sha: String,
    pub web_url: String,
}

/// The newest pipeline for `head` (glab lists newest first): GitLab runs one pipeline per push,
/// so it stands for every "workflow".
pub fn parse_pipelines(bytes: &[u8], head: &str) -> Result<Vec<t::CheckRun>, GitError> {
    let list: Vec<Pipeline> = parse("glab ci list", bytes)?;
    Ok(list
        .into_iter()
        .filter(|p| p.sha == head)
        .take(1)
        .map(|p| t::CheckRun {
            id: p.id,
            pipeline: format!("pipeline #{}", p.id),
            title: p.source,
            state: status_state(&p.status),
            branch: p.git_ref,
            head_sha: p.sha,
            url: p.web_url,
            attempt: 1,
        })
        .collect())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct GlIssue {
    pub iid: u64,
    pub title: String,
    pub author: User,
    pub labels: Vec<String>,
    pub assignees: Vec<User>,
    pub web_url: String,
    pub updated_at: String,
}

pub fn parse_issues(bytes: &[u8]) -> Result<Vec<t::Issue>, GitError> {
    let list: Vec<GlIssue> = parse("glab issue list", bytes)?;
    Ok(list
        .into_iter()
        .map(|i| t::Issue {
            number: i.iid,
            title: i.title,
            author: i.author.into(),
            labels: i.labels,
            assignees: i.assignees.into_iter().map(Into::into).collect(),
            url: i.web_url,
            updated_at: i.updated_at,
            parent: None,
        })
        .collect())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Links {
    #[serde(rename = "self")]
    pub self_url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct GlRelease {
    pub tag_name: String,
    pub name: String,
    pub released_at: String,
    pub upcoming_release: bool,
    #[serde(rename = "_links")]
    pub links: Links,
}

/// One note as GitLab's REST API gives it for `.../notes` (the fields read here).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct PlainNote {
    id: u64,
    #[serde(rename = "type")]
    kind: Option<String>,
    author: Option<Author>,
    body: String,
    created_at: String,
    updated_at: String,
    system: bool,
}

/// The conversation from `glab api .../notes --paginate` (one array per page): comments only;
/// system notes ("added 2 commits") and comments on lines (`DiffNote`, shown with the diff)
/// are left out. Pure.
pub fn parse_notes(bytes: &[u8]) -> Result<Vec<t::TimelineItem>, GitError> {
    let mut out = Vec::new();
    for page in serde_json::Deserializer::from_slice(bytes).into_iter::<Vec<PlainNote>>() {
        let page = page.map_err(|e| GitError::Parse {
            what: "glab api notes",
            detail: e.to_string(),
        })?;
        for n in page {
            if n.system || n.kind.as_deref() == Some("DiffNote") {
                continue;
            }
            out.push(t::TimelineItem {
                id: n.id.to_string(),
                kind: t::TimelineKind::Comment,
                author: t::ForgeUser::new(n.author.map(|a| a.username).unwrap_or_default()),
                edited: !n.updated_at.is_empty() && n.updated_at != n.created_at,
                body: n.body,
                created_at: n.created_at,
                url: String::new(),
            });
        }
    }
    out.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    Ok(out)
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct IssueObject {
    iid: u64,
    title: String,
    description: Option<String>,
    author: Option<Author>,
    /// `opened` or `closed`.
    state: String,
    labels: Vec<String>,
    assignees: Vec<Author>,
    created_at: String,
    web_url: String,
}

/// One issue from `glab api projects/:id/issues/:iid`, with its comments read separately.
pub fn parse_issue(bytes: &[u8], notes: Vec<t::TimelineItem>) -> Result<t::IssueDetail, GitError> {
    let i: IssueObject = parse_object("glab api issue", bytes)?;
    Ok(t::IssueDetail {
        number: i.iid,
        title: i.title,
        body: i.description.unwrap_or_default(),
        author: t::ForgeUser::new(i.author.map(|a| a.username).unwrap_or_default()),
        state: if i.state == "opened" {
            state::OPEN
        } else {
            state::CLOSED
        }
        .into(),
        labels: i.labels,
        assignees: i
            .assignees
            .into_iter()
            .map(|a| t::ForgeUser::new(a.username))
            .collect(),
        created_at: i.created_at,
        comments: notes,
        url: i.web_url,
    })
}

/// The address of an issue GitLab just made (`web_url`).
pub fn parse_web_url(bytes: &[u8]) -> Result<String, GitError> {
    #[derive(Deserialize)]
    struct Made {
        web_url: String,
    }
    Ok(parse_object::<Made>("glab api", bytes)?.web_url)
}

pub fn parse_releases(bytes: &[u8]) -> Result<Vec<t::Release>, GitError> {
    let list: Vec<GlRelease> = parse("glab release list", bytes)?;
    Ok(list
        .into_iter()
        .map(|r| t::Release {
            tag: r.tag_name,
            name: r.name,
            url: r.links.self_url,
            published_at: r.released_at,
            draft: false,
            prerelease: r.upcoming_release,
        })
        .collect())
}

pub fn parse_user(bytes: &[u8]) -> Result<String, GitError> {
    let u: User = parse_object("glab api user", bytes)?;
    if u.username.is_empty() {
        return Err(GitError::Parse {
            what: "glab api user",
            detail: "no username".into(),
        });
    }
    Ok(u.username)
}

pub fn parse_default_branch(bytes: &[u8]) -> Result<String, GitError> {
    #[derive(Deserialize)]
    struct Project {
        default_branch: String,
    }
    let p: Project = parse_object("glab api project", bytes)?;
    Ok(p.default_branch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_jobs_read_with_their_stage() {
        let j = parse_run_jobs(
            br#"[{"id":3,"name":"test","stage":"check","status":"failed","web_url":"u"}]"#,
        )
        .unwrap();
        assert_eq!((j[0].id, j[0].stage.as_str()), (3, "check"));
        assert_eq!(j[0].state, CheckState::Fail);
    }

    #[test]
    fn labels_and_members_read_every_page() {
        let l = parse_labels(
            br##"[{"name":"bug","color":"#d9534f"}][{"name":"ui","color":"#428bca"}]"##,
        )
        .unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].color, "d9534f");
        let m = parse_members(br#"[{"username":"ann"},{"username":"bob"}]"#).unwrap();
        assert_eq!(m[1].login, "bob");
        assert!(parse_labels(b"nope").is_err());
        assert!(parse_labels(b"").unwrap().is_empty());
    }

    #[test]
    fn a_draft_note_names_its_text_note() {
        let c = t::NewReviewComment {
            path: "a.rs".into(),
            line: 4,
            body: "hm".into(),
            ..Default::default()
        };
        let refs = DiffRefs {
            base_sha: "b".into(),
            head_sha: "h".into(),
            start_sha: "s".into(),
        };
        let v: serde_json::Value = serde_json::from_str(&new_draft_note(&c, &refs)).unwrap();
        assert_eq!(v["note"], "hm");
        assert!(v.get("body").is_none());
        assert_eq!(v["position"]["new_line"], 4);
        assert_eq!(v["position"]["head_sha"], "h");
    }

    #[test]
    fn merge_requests_read_drafts_forks_pipelines_and_people() {
        let mrs = parse_mr_list(include_bytes!("fixtures/mr_list.json")).unwrap();
        assert_eq!(mrs.len(), 2);
        let a = &mrs[0];
        assert_eq!((a.number, a.state.as_str()), (42, state::OPEN));
        assert_eq!(a.local_branch(), Some("feature/parser"));
        assert!(a.assigned_to("me-reviewer") && a.wants_review_from("ME-REVIEWER"));
        assert_eq!(
            a.checks(),
            CheckState::None,
            "the list has no pipeline here"
        );
        let b = &mrs[1];
        assert!(b.is_draft && b.from_fork);
        assert_eq!(b.local_branch(), None);
        assert_eq!(b.checks(), CheckState::Fail);
        assert!(parse_mr_list(b"").unwrap().is_empty());
        assert!(parse_mr_list(b"nope").is_err());
    }

    #[test]
    fn the_detail_joins_view_approvals_and_commits() {
        let m = parse_mr_view(include_bytes!("fixtures/mr_view.json")).unwrap();
        let a = parse_approvals(include_bytes!("fixtures/approvals.json")).unwrap();
        let c = parse_commits(include_bytes!("fixtures/commits.json")).unwrap();
        let d = detail(m, &a, c);
        assert_eq!(d.review_decision, review::REVIEW_REQUIRED);
        assert_eq!(d.reviews[0].author.login, "carol");
        assert_eq!(d.review_requests[0].who(), "me-reviewer");
        assert!(d.body.starts_with("Reads the thing"));
        assert!(d.base_sha.ends_with("abc") && d.head_sha.starts_with("1111"));
        assert_eq!(d.labels, ["backend", "parser"]);
        assert_eq!(d.commits[0].authors[0].name, "Alice");
        let ok = Approvals {
            approved: true,
            ..Default::default()
        };
        assert_eq!(ok.decision(), review::APPROVED);
    }

    #[test]
    fn jobs_and_pipelines_are_checks() {
        let jobs = parse_jobs(include_bytes!("fixtures/jobs.json")).unwrap();
        let states: Vec<_> = jobs.iter().map(|j| j.state).collect();
        assert_eq!(
            states,
            [CheckState::Pending, CheckState::Pass, CheckState::Neutral]
        );
        assert_eq!(jobs[0].pipeline, "test");
        let head = "1111111111111111111111111111111111111111";
        let runs = parse_pipelines(include_bytes!("fixtures/ci_list.json"), head).unwrap();
        assert_eq!(runs.len(), 1, "the newest pipeline only");
        assert_eq!((runs[0].id, runs[0].state), (5000, CheckState::Fail));
        assert!(
            parse_pipelines(include_bytes!("fixtures/ci_list.json"), "other")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn issues_releases_user_and_project() {
        let i = parse_issues(include_bytes!("fixtures/issue_list.json")).unwrap();
        assert_eq!((i[0].number, i[0].labels[0].as_str()), (3, "bug"));
        let r = parse_releases(include_bytes!("fixtures/release_list.json")).unwrap();
        assert_eq!(r[0].url, "https://gitlab.com/g/p/-/releases/v1.2.0");
        assert!(r[1].prerelease);
        assert_eq!(
            parse_user(include_bytes!("fixtures/user.json")).unwrap(),
            "me-reviewer"
        );
        assert!(parse_user(b"{}").is_err());
        assert_eq!(
            parse_default_branch(include_bytes!("fixtures/project.json")).unwrap(),
            "trunk"
        );
    }

    #[test]
    fn notes_are_the_conversation_without_system_and_line_notes() {
        let items = parse_notes(include_bytes!("fixtures/notes.json")).unwrap();
        let who: Vec<&str> = items.iter().map(|i| i.author.login.as_str()).collect();
        assert_eq!(who, ["ann", "bob"]);
        assert!(items[1].edited);
        assert!(!items[0].edited);
        assert!(parse_notes(b"").unwrap().is_empty());
    }

    #[test]
    fn an_issue_in_full() {
        let i = parse_issue(include_bytes!("fixtures/issue_view.json"), Vec::new()).unwrap();
        assert_eq!(i.number, 3);
        assert_eq!(i.state, state::OPEN);
        assert_eq!(i.labels, ["bug"]);
        assert_eq!(i.assignees, [t::ForgeUser::new("ann")]);
        assert_eq!(i.body, "It breaks when clicked.");
        assert_eq!(
            parse_web_url(br#"{"iid":4,"web_url":"https://gitlab.com/g/p/-/issues/4"}"#).unwrap(),
            "https://gitlab.com/g/p/-/issues/4"
        );
    }
}
