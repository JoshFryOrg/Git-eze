//! Pure parsers for `gh ... --json` output, each with fixture tests below. The fixtures in
//! `fixtures/` were recorded from gh 2.103 against a public repository and trimmed; nothing here
//! calls `gh`.

use serde::Deserialize;

use crate::git::GitError;

fn parse<T: for<'de> Deserialize<'de>>(what: &'static str, bytes: &[u8]) -> Result<T, GitError> {
    // `gh` prints nothing at all for some empty results.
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

use crate::forge::types as t;
pub use crate::forge::types::{CheckState, rollup};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Login {
    #[serde(default)]
    pub login: String,
}

/// One entry of `statusCheckRollup`: a check run (Actions and apps) or a commit status.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RollupItem {
    #[serde(rename = "__typename")]
    pub typename: String,
    pub name: String,
    pub context: String,
    pub status: String,
    pub conclusion: String,
    pub state: String,
    pub details_url: String,
    pub target_url: String,
    pub workflow_name: String,
}

impl RollupItem {
    pub fn check_state(&self) -> CheckState {
        if self.typename == "StatusContext" {
            return match self.state.as_str() {
                "SUCCESS" => CheckState::Pass,
                "FAILURE" | "ERROR" => CheckState::Fail,
                _ => CheckState::Pending,
            };
        }
        if self.status != "COMPLETED" {
            return CheckState::Pending;
        }
        match self.conclusion.as_str() {
            "SUCCESS" => CheckState::Pass,
            "SKIPPED" | "NEUTRAL" | "STALE" => CheckState::Neutral,
            _ => CheckState::Fail, // FAILURE, CANCELLED, TIMED_OUT, ACTION_REQUIRED, STARTUP_FAILURE
        }
    }
}

/// A user or team asked to review.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ReviewRequest {
    #[serde(rename = "__typename")]
    pub typename: String,
    pub login: String,
    pub name: String,
    pub slug: String,
}

impl ReviewRequest {
    /// The login of a user, or the team's name.
    pub fn who(&self) -> &str {
        if self.login.is_empty() {
            &self.name
        } else {
            &self.login
        }
    }
}

/// One open pull request from `gh pr list --json` (fields in `args::PR_LIST_FIELDS`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub author: Login,
    /// The accounts the pull request is assigned to.
    pub assignees: Vec<Login>,
    pub state: String,
    pub is_draft: bool,
    /// `APPROVED`, `CHANGES_REQUESTED`, `REVIEW_REQUIRED` or empty.
    pub review_decision: String,
    pub review_requests: Vec<ReviewRequest>,
    pub status_check_rollup: Vec<RollupItem>,
    pub head_ref_name: String,
    pub head_ref_oid: String,
    pub head_repository_owner: Login,
    pub base_ref_name: String,
    /// The head branch lives in a fork.
    pub is_cross_repository: bool,
    pub url: String,
    pub updated_at: String,
}

impl PullRequest {
    pub fn checks(&self) -> CheckState {
        rollup(self.status_check_rollup.iter().map(RollupItem::check_state))
    }

    /// `login` is asked to review it (a team request is not matched: gh does not say who is in it).
    pub fn wants_review_from(&self, login: &str) -> bool {
        !login.is_empty()
            && self
                .review_requests
                .iter()
                .any(|r| r.login.eq_ignore_ascii_case(login))
    }

    /// `login` is one of its assignees.
    pub fn assigned_to(&self, login: &str) -> bool {
        !login.is_empty()
            && self
                .assignees
                .iter()
                .any(|a| a.login.eq_ignore_ascii_case(login))
    }

    /// The local branch this pull request is for: its head branch, unless it comes from a fork.
    pub fn local_branch(&self) -> Option<&str> {
        (!self.is_cross_repository).then_some(self.head_ref_name.as_str())
    }
}

pub fn parse_pr_list(bytes: &[u8]) -> Result<Vec<PullRequest>, GitError> {
    parse("gh pr list", bytes)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrCommit {
    pub oid: String,
    pub message_headline: String,
    pub message_body: String,
    pub authors: Vec<CommitAuthor>,
    pub authored_date: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct CommitAuthor {
    pub login: String,
    pub name: String,
    pub email: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PrFile {
    pub path: String,
    pub additions: u64,
    pub deletions: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Review {
    pub author: Login,
    /// `APPROVED`, `CHANGES_REQUESTED`, `COMMENTED`, `DISMISSED`, `PENDING`.
    pub state: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Label {
    pub name: String,
    #[serde(default)]
    pub color: String,
}

/// The allowed merge methods from `args::merge_settings`; all three when none is said.
pub fn parse_merge_methods(bytes: &[u8]) -> Result<Vec<t::MergeMethod>, GitError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct M {
        #[serde(default = "yes")]
        merge_commit_allowed: bool,
        #[serde(default = "yes")]
        squash_merge_allowed: bool,
        #[serde(default = "yes")]
        rebase_merge_allowed: bool,
    }
    fn yes() -> bool {
        true
    }
    let m: M = serde_json::from_slice(bytes).map_err(|e| GitError::Parse {
        what: "gh repo view",
        detail: e.to_string(),
    })?;
    let out: Vec<t::MergeMethod> = [
        (m.merge_commit_allowed, t::MergeMethod::Merge),
        (m.squash_merge_allowed, t::MergeMethod::Squash),
        (m.rebase_merge_allowed, t::MergeMethod::Rebase),
    ]
    .into_iter()
    .filter_map(|(on, k)| on.then_some(k))
    .collect();
    Ok(if out.is_empty() {
        t::MergeMethod::ALL.to_vec()
    } else {
        out
    })
}

/// The labels from `gh label list --json name,color`.
pub fn parse_labels(bytes: &[u8]) -> Result<Vec<t::LabelInfo>, GitError> {
    let list: Vec<Label> = parse("gh label list", bytes)?;
    Ok(list
        .into_iter()
        .map(|l| t::LabelInfo {
            name: l.name,
            color: l.color.trim_start_matches('#').to_string(),
        })
        .collect())
}

/// One login per line, from `gh api ... --jq '.[].login'` (every page).
pub fn parse_logins(bytes: &[u8]) -> Vec<t::ForgeUser> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(t::ForgeUser::new)
        .collect()
}

/// A comment's number from its address (`...#issuecomment-123`); empty when it has none.
pub fn comment_id(url: &str) -> String {
    url.rsplit_once("#issuecomment-")
        .map(|(_, n)| n)
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or_default()
        .to_string()
}

/// One pull request in full, from `gh pr view --json` (fields in `args::PR_VIEW_FIELDS`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrDetail {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub author: Login,
    pub assignees: Vec<Login>,
    pub state: String,
    pub is_draft: bool,
    pub review_decision: String,
    pub review_requests: Vec<ReviewRequest>,
    pub latest_reviews: Vec<Review>,
    pub labels: Vec<Label>,
    pub commits: Vec<PrCommit>,
    pub files: Vec<PrFile>,
    pub head_ref_name: String,
    pub head_ref_oid: String,
    pub base_ref_name: String,
    pub base_ref_oid: String,
    pub is_cross_repository: bool,
    pub mergeable: String,
    pub url: String,
}

pub fn parse_pr_view(bytes: &[u8]) -> Result<PrDetail, GitError> {
    parse("gh pr view", bytes)
}

/// One check from `gh pr checks --json` (fields in `args::PR_CHECKS_FIELDS`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Check {
    pub name: String,
    pub workflow: String,
    /// `pass`, `fail`, `pending`, `skipping` or `cancel`.
    pub bucket: String,
    pub state: String,
    pub link: String,
    pub description: String,
}

impl Check {
    pub fn check_state(&self) -> CheckState {
        match self.bucket.as_str() {
            "pass" => CheckState::Pass,
            "fail" | "cancel" => CheckState::Fail,
            "skipping" => CheckState::Neutral,
            _ => CheckState::Pending,
        }
    }
}

pub fn parse_checks(bytes: &[u8]) -> Result<Vec<Check>, GitError> {
    parse("gh pr checks", bytes)
}

/// One workflow run from `gh run list --json` (fields in `args::RUN_LIST_FIELDS`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Run {
    pub database_id: u64,
    pub workflow_name: String,
    pub display_title: String,
    /// `queued`, `in_progress`, `completed`...
    pub status: String,
    /// `success`, `failure`, `cancelled`, `skipped`... (empty until completed).
    pub conclusion: String,
    pub head_branch: String,
    pub head_sha: String,
    pub url: String,
    pub attempt: u32,
}

impl Run {
    pub fn check_state(&self) -> CheckState {
        if self.status != "completed" {
            return CheckState::Pending;
        }
        match self.conclusion.as_str() {
            "success" => CheckState::Pass,
            "skipped" | "neutral" => CheckState::Neutral,
            _ => CheckState::Fail,
        }
    }
}

/// The jobs of `gh run view --json jobs`.
pub fn parse_run_jobs(bytes: &[u8]) -> Result<Vec<t::RunJob>, GitError> {
    #[derive(Deserialize, Default)]
    #[serde(rename_all = "camelCase", default)]
    struct Job {
        database_id: u64,
        name: String,
        status: String,
        conclusion: String,
        url: String,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct View {
        jobs: Vec<Job>,
    }
    let v: View = serde_json::from_slice(bytes).map_err(|e| GitError::Parse {
        what: "gh run view",
        detail: e.to_string(),
    })?;
    Ok(v.jobs
        .into_iter()
        .map(|j| {
            let state = Run {
                status: j.status,
                conclusion: j.conclusion,
                ..Default::default()
            }
            .check_state();
            t::RunJob {
                id: j.database_id,
                name: j.name,
                stage: String::new(),
                state,
                url: j.url,
            }
        })
        .collect())
}

/// `gh run view --log` prints `job<TAB>step<TAB>time text` per line: only the step and text
/// are kept.
pub fn job_log_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(|l| {
            let mut parts = l.splitn(3, '\t');
            match (parts.next(), parts.next(), parts.next()) {
                (Some(_), Some(step), Some(rest)) => {
                    // The text starts after its timestamp.
                    let text = rest.split_once(' ').map_or(rest, |(_, t)| t);
                    format!("{step} | {text}")
                }
                _ => l.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn parse_runs(bytes: &[u8]) -> Result<Vec<Run>, GitError> {
    parse("gh run list", bytes)
}

/// The runs that describe `head` now: the newest run of each workflow for that commit (gh lists
/// newest first).
pub fn runs_for_head(runs: &[Run], head: &str) -> Vec<Run> {
    let mut seen = std::collections::HashSet::new();
    runs.iter()
        .filter(|r| r.head_sha == head)
        .filter(|r| seen.insert(r.workflow_name.clone()))
        .cloned()
        .collect()
}

/// One open issue from `gh issue list --json` (fields in `args::ISSUE_LIST_FIELDS`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub author: Login,
    pub labels: Vec<Label>,
    pub assignees: Vec<Login>,
    pub url: String,
    pub updated_at: String,
}

pub fn parse_issues(bytes: &[u8]) -> Result<Vec<Issue>, GitError> {
    parse("gh issue list", bytes)
}

/// Each open issue's parent (GitHub sub-issues), from `args::issue_parents`'s GraphQL answer:
/// `(child, parent)` pairs; issues with no parent are left out.
pub fn parse_issue_parents(bytes: &[u8]) -> Result<Vec<(u64, u64)>, GitError> {
    #[derive(Deserialize)]
    struct Answer {
        data: Data,
    }
    #[derive(Deserialize)]
    struct Data {
        repository: Repository,
    }
    #[derive(Deserialize)]
    struct Repository {
        issues: Nodes,
    }
    #[derive(Deserialize)]
    struct Nodes {
        #[serde(default)]
        nodes: Vec<Node>,
    }
    #[derive(Deserialize)]
    struct Node {
        number: u64,
        #[serde(default)]
        parent: Option<Parent>,
    }
    #[derive(Deserialize)]
    struct Parent {
        number: u64,
    }
    let a: Answer = parse("gh api graphql", bytes)?;
    Ok(a.data
        .repository
        .issues
        .nodes
        .into_iter()
        .filter_map(|n| n.parent.map(|p| (n.number, p.number)))
        .collect())
}

/// Who `gh` is signed in as on github.com, from `gh auth status --json hosts`; `None` when no
/// account there is signed in and working. Only the login is read: gh never prints a token here
/// (the app never passes `--show-token`).
pub fn parse_auth_login(bytes: &[u8]) -> Result<Option<String>, GitError> {
    #[derive(Deserialize)]
    struct Status {
        #[serde(default)]
        hosts: std::collections::HashMap<String, Vec<Account>>,
    }
    #[derive(Deserialize)]
    struct Account {
        #[serde(default)]
        state: String,
        #[serde(default)]
        active: bool,
        #[serde(default)]
        login: String,
    }
    let s: Status = serde_json::from_slice(bytes).map_err(|e| GitError::Parse {
        what: "gh auth status",
        detail: e.to_string(),
    })?;
    Ok(s.hosts.get("github.com").and_then(|accounts| {
        accounts
            .iter()
            .find(|a| a.active && a.state == "success")
            .map(|a| a.login.clone())
    }))
}

/// The repository's default branch from `gh repo view --json defaultBranchRef`.
pub fn parse_default_branch(bytes: &[u8]) -> Result<String, GitError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct View {
        default_branch_ref: Login2,
    }
    #[derive(Deserialize)]
    struct Login2 {
        name: String,
    }
    let v: View = serde_json::from_slice(bytes).map_err(|e| GitError::Parse {
        what: "gh repo view",
        detail: e.to_string(),
    })?;
    Ok(v.default_branch_ref.name)
}

// Conversions into the neutral types (`forge::types`).

impl From<Login> for t::ForgeUser {
    fn from(l: Login) -> Self {
        t::ForgeUser { login: l.login }
    }
}

impl From<ReviewRequest> for t::Reviewer {
    fn from(r: ReviewRequest) -> Self {
        if r.login.is_empty() {
            t::Reviewer {
                login: String::new(),
                team: r.name,
            }
        } else {
            t::Reviewer {
                login: r.login,
                team: String::new(),
            }
        }
    }
}

fn users(v: Vec<Login>) -> Vec<t::ForgeUser> {
    v.into_iter().map(Into::into).collect()
}

fn reviewers(v: Vec<ReviewRequest>) -> Vec<t::Reviewer> {
    v.into_iter().map(Into::into).collect()
}

impl From<PullRequest> for t::ChangeRequest {
    fn from(p: PullRequest) -> Self {
        t::ChangeRequest {
            checks_state: p.checks(),
            number: p.number,
            title: p.title,
            author: p.author.into(),
            assignees: users(p.assignees),
            state: p.state,
            is_draft: p.is_draft,
            review_decision: p.review_decision,
            review_requests: reviewers(p.review_requests),
            head_branch: p.head_ref_name,
            head_sha: p.head_ref_oid,
            base_branch: p.base_ref_name,
            from_fork: p.is_cross_repository,
            url: p.url,
            updated_at: p.updated_at,
        }
    }
}

impl From<PrDetail> for t::ChangeRequestDetail {
    fn from(d: PrDetail) -> Self {
        t::ChangeRequestDetail {
            number: d.number,
            title: d.title,
            body: d.body,
            author: d.author.into(),
            state: d.state,
            is_draft: d.is_draft,
            review_decision: d.review_decision,
            review_requests: reviewers(d.review_requests),
            reviews: d
                .latest_reviews
                .into_iter()
                .map(|r| t::Review {
                    author: r.author.into(),
                    state: r.state,
                })
                .collect(),
            labels: d.labels.into_iter().map(|l| l.name).collect(),
            assignees: d.assignees.into_iter().map(Into::into).collect(),
            commits: d
                .commits
                .into_iter()
                .map(|c| t::ChangeCommit {
                    id: c.oid,
                    subject: c.message_headline,
                    body: c.message_body.trim().to_string(),
                    authors: c
                        .authors
                        .into_iter()
                        .map(|a| t::CommitAuthor {
                            login: a.login,
                            name: a.name,
                            email: a.email,
                        })
                        .collect(),
                    date: c.authored_date,
                })
                .collect(),
            files: d
                .files
                .into_iter()
                .map(|f| t::ChangeFile {
                    path: f.path,
                    additions: f.additions,
                    deletions: f.deletions,
                })
                .collect(),
            head_branch: d.head_ref_name,
            head_sha: d.head_ref_oid,
            base_branch: d.base_ref_name,
            base_sha: d.base_ref_oid,
            from_fork: d.is_cross_repository,
            mergeable: d.mergeable,
            url: d.url,
        }
    }
}

impl From<Check> for t::Check {
    fn from(c: Check) -> Self {
        t::Check {
            state: c.check_state(),
            name: c.name,
            pipeline: c.workflow,
            link: c.link,
            description: c.description,
        }
    }
}

impl From<Run> for t::CheckRun {
    fn from(r: Run) -> Self {
        t::CheckRun {
            state: r.check_state(),
            id: r.database_id,
            pipeline: r.workflow_name,
            title: r.display_title,
            branch: r.head_branch,
            head_sha: r.head_sha,
            url: r.url,
            attempt: r.attempt,
        }
    }
}

impl From<Issue> for t::Issue {
    fn from(i: Issue) -> Self {
        t::Issue {
            number: i.number,
            title: i.title,
            author: i.author.into(),
            labels: i.labels.into_iter().map(|l| l.name).collect(),
            assignees: i.assignees.into_iter().map(Into::into).collect(),
            url: i.url,
            updated_at: i.updated_at,
            parent: None,
        }
    }
}

/// One release from `gh release list --json` (fields in `args::RELEASE_LIST_FIELDS`); gh gives
/// no URL there, so the caller builds it from the repository.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GhRelease {
    pub tag_name: String,
    pub name: String,
    pub is_draft: bool,
    pub is_prerelease: bool,
    pub published_at: String,
}

pub fn parse_releases(bytes: &[u8], repo: &str) -> Result<Vec<t::Release>, GitError> {
    let list: Vec<GhRelease> = parse("gh release list", bytes)?;
    Ok(list
        .into_iter()
        .map(|r| t::Release {
            url: format!("https://github.com/{repo}/releases/tag/{}", r.tag_name),
            tag: r.tag_name,
            name: r.name,
            published_at: r.published_at,
            draft: r.is_draft,
            prerelease: r.is_prerelease,
        })
        .collect())
}

/// Every item converted.
/// One comment from `gh pr view --json comments` or `gh issue view --json comments`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Comment {
    pub author: Login,
    pub body: String,
    pub created_at: String,
    pub includes_created_edit: bool,
    pub is_minimized: bool,
    pub url: String,
}

impl From<Comment> for t::TimelineItem {
    fn from(c: Comment) -> Self {
        t::TimelineItem {
            id: comment_id(&c.url),
            kind: t::TimelineKind::Comment,
            author: t::ForgeUser::new(c.author.login),
            body: c.body,
            created_at: c.created_at,
            edited: c.includes_created_edit,
            url: c.url,
        }
    }
}

/// One review from `gh pr view --json reviews`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TimelineReview {
    pub author: Login,
    pub body: String,
    pub submitted_at: String,
    pub includes_created_edit: bool,
    /// `APPROVED`, `CHANGES_REQUESTED`, `COMMENTED`, `DISMISSED` or `PENDING`.
    pub state: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct Conversation {
    comments: Vec<Comment>,
    reviews: Vec<TimelineReview>,
}

/// A pull request's conversation from `gh pr view --json comments,reviews`, oldest first.
/// Hidden (minimized) comments and pending reviews (the viewer's own draft) are left out; a
/// review with no words is kept, since its state says something.
pub fn parse_timeline(bytes: &[u8]) -> Result<Vec<t::TimelineItem>, GitError> {
    let text = String::from_utf8_lossy(bytes);
    let c: Conversation = if text.trim().is_empty() {
        Conversation::default()
    } else {
        parse("gh pr view", bytes)?
    };
    let mut out: Vec<t::TimelineItem> = c
        .comments
        .into_iter()
        .filter(|c| !c.is_minimized)
        .map(Into::into)
        .collect();
    out.extend(
        c.reviews
            .into_iter()
            .filter(|r| r.state != "PENDING")
            .filter(|r| r.state != "COMMENTED" || !r.body.trim().is_empty())
            .map(|r| t::TimelineItem {
                id: String::new(),
                kind: t::TimelineKind::Review(r.state),
                author: t::ForgeUser::new(r.author.login),
                body: r.body,
                created_at: r.submitted_at,
                edited: r.includes_created_edit,
                url: String::new(),
            }),
    );
    out.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    Ok(out)
}

/// One issue in full from `gh issue view --json` (fields in `args::ISSUE_VIEW_FIELDS`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct IssueView {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub author: Login,
    pub state: String,
    pub labels: Vec<Label>,
    pub assignees: Vec<Login>,
    pub created_at: String,
    pub comments: Vec<Comment>,
    pub url: String,
}

pub fn parse_issue_view(bytes: &[u8]) -> Result<t::IssueDetail, GitError> {
    let i: IssueView = parse("gh issue view", bytes)?;
    Ok(t::IssueDetail {
        number: i.number,
        title: i.title,
        body: i.body,
        author: t::ForgeUser::new(i.author.login),
        state: if i.state == "OPEN" {
            t::state::OPEN
        } else {
            t::state::CLOSED
        }
        .into(),
        labels: i.labels.into_iter().map(|l| l.name).collect(),
        assignees: i
            .assignees
            .into_iter()
            .map(|a| t::ForgeUser::new(a.login))
            .collect(),
        created_at: i.created_at,
        comments: i
            .comments
            .into_iter()
            .filter(|c| !c.is_minimized)
            .map(Into::into)
            .collect(),
        url: i.url,
    })
}

pub fn neutral<A, B: From<A>>(v: Vec<A>) -> Vec<B> {
    v.into_iter().map(Into::into).collect()
}

/// One comment from `GET repos/{repo}/pulls/{n}/comments`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ReviewComment {
    pub id: u64,
    pub user: Option<Login>,
    pub path: String,
    pub line: Option<u32>,
    pub body: String,
    pub created_at: String,
    pub in_reply_to_id: Option<u64>,
    pub html_url: String,
}

impl From<ReviewComment> for t::ReviewComment {
    fn from(c: ReviewComment) -> Self {
        t::ReviewComment {
            id: c.id,
            author: t::ForgeUser::new(c.user.map(|u| u.login).unwrap_or_default()),
            path: c.path,
            line: c.line,
            body: c.body,
            created_at: c.created_at,
            in_reply_to: c.in_reply_to_id,
            url: c.html_url,
            thread: String::new(),
        }
    }
}

/// `gh api --paginate` prints one JSON array per page, back to back; every page is read.
pub fn parse_review_comments(bytes: &[u8]) -> Result<Vec<t::ReviewComment>, GitError> {
    let mut out = Vec::new();
    for page in serde_json::Deserializer::from_slice(bytes).into_iter::<Vec<ReviewComment>>() {
        let page = page.map_err(|e| GitError::Parse {
            what: "gh api comments",
            detail: e.to_string(),
        })?;
        out.extend(page.into_iter().map(t::ReviewComment::from));
    }
    Ok(out)
}

/// The body of `args::pr_review_submit`: the verdict as GitHub's event word, the summary, and
/// each comment on the new side of its line or range.
pub fn review_json(r: &t::NewReview) -> String {
    let event = match r.verdict {
        Some(t::ReviewKind::Approve) => "APPROVE",
        Some(t::ReviewKind::RequestChanges) => "REQUEST_CHANGES",
        None => "COMMENT",
    };
    let comments: Vec<serde_json::Value> = r
        .comments
        .iter()
        .map(|c| {
            let mut o = serde_json::json!({
                "path": c.path, "line": c.line, "side": "RIGHT", "body": c.body,
            });
            if c.start_line != 0 && c.start_line < c.line {
                o["start_line"] = c.start_line.into();
                o["start_side"] = "RIGHT".into();
            }
            o
        })
        .collect();
    serde_json::json!({
        "commit_id": r.commit, "event": event, "body": r.body, "comments": comments,
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_methods_follow_the_repository() {
        let m = parse_merge_methods(
            br#"{"mergeCommitAllowed":false,"squashMergeAllowed":true,"rebaseMergeAllowed":false}"#,
        )
        .unwrap();
        assert_eq!(m, [t::MergeMethod::Squash]);
        assert_eq!(parse_merge_methods(b"{}").unwrap().len(), 3);
    }

    #[test]
    fn run_jobs_and_logs_read() {
        let j = parse_run_jobs(include_bytes!("fixtures/run_jobs.json")).unwrap();
        assert_eq!(j.len(), 2);
        assert_eq!((j[0].id, j[0].state), (101, CheckState::Pass));
        assert_eq!(j[1].state, CheckState::Fail);
        let log =
            job_log_text(b"build\tRun tests\t2026-12-18T10:00:00.0Z test a ... FAILED\nplain");
        assert_eq!(log, "Run tests | test a ... FAILED\nplain");
        assert!(parse_run_jobs(b"nope").is_err());
    }

    #[test]
    fn labels_logins_and_comment_ids_read() {
        let l =
            parse_labels(br##"[{"name":"bug","color":"d73a4a"},{"name":"x","color":"#00ff00"}]"##)
                .unwrap();
        assert_eq!(l[0].color, "d73a4a");
        assert_eq!(l[1].color, "00ff00");
        assert_eq!(parse_logins(b"ann\n\nbob\n").len(), 2);
        assert_eq!(
            comment_id("https://github.com/o/r/pull/1#issuecomment-99"),
            "99"
        );
        assert_eq!(comment_id("https://github.com/o/r/pull/1"), "");
        assert_eq!(comment_id("x#issuecomment-1a"), "");
        let d = parse_pr_view(br#"{"assignees":[{"login":"ann"}]}"#).unwrap();
        assert_eq!(t::ChangeRequestDetail::from(d).assignees[0].login, "ann");
    }

    #[test]
    fn a_review_is_one_json_with_every_comment() {
        let r = crate::forge::NewReview {
            verdict: Some(t::ReviewKind::RequestChanges),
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
        assert_eq!(v["event"], "REQUEST_CHANGES");
        assert_eq!(v["commit_id"], "abc");
        assert_eq!(v["comments"][0]["start_line"], 3);
        assert_eq!(v["comments"][0]["line"], 5);
        assert!(v["comments"][1].get("start_line").is_none());
        let plain = crate::forge::NewReview::default();
        assert!(review_json(&plain).contains("\"COMMENT\""));
    }

    const PR_LIST: &str = include_str!("fixtures/pr_list.json");
    const PR_VIEW: &str = include_str!("fixtures/pr_view.json");
    const PR_CHECKS: &str = include_str!("fixtures/pr_checks.json");
    const RUN_LIST: &str = include_str!("fixtures/run_list.json");
    const ISSUE_LIST: &str = include_str!("fixtures/issue_list.json");

    #[test]
    fn pr_list_reads_states_drafts_forks_and_checks() {
        let prs = parse_pr_list(PR_LIST.as_bytes()).unwrap();
        assert_eq!(prs.len(), 4);
        let bot = &prs[0];
        assert_eq!(bot.number, 15341);
        assert_eq!(bot.author.login, "app/dependabot");
        assert_eq!(bot.review_decision, "REVIEW_REQUIRED");
        // Skipped, success and a passing commit status: a pass.
        assert_eq!(bot.checks(), CheckState::Pass);
        assert_eq!(bot.local_branch(), Some(bot.head_ref_name.as_str()));
        assert_eq!(bot.review_requests[0].who(), "cli");

        let draft = &prs[1];
        assert!(draft.is_draft);
        assert_eq!(draft.checks(), CheckState::None, "no checks at all");
        assert!(draft.wants_review_from("Me-Reviewer"));
        assert!(
            !bot.wants_review_from("me-reviewer"),
            "a team is not matched"
        );

        let fork = &prs[2];
        assert!(fork.is_cross_repository);
        assert_eq!(fork.local_branch(), None, "a fork's `trunk` is not ours");
        assert_eq!(
            fork.checks(),
            CheckState::Fail,
            "a failure beats a run in progress"
        );

        assert_eq!(prs[3].checks(), CheckState::Pending);
    }

    #[test]
    fn converts_into_the_neutral_types() {
        let prs: Vec<t::ChangeRequest> = neutral(parse_pr_list(PR_LIST.as_bytes()).unwrap());
        assert_eq!(prs[2].local_branch(), None);
        assert_eq!(prs[2].checks(), CheckState::Fail);
        assert_eq!(prs[0].review_requests[0].who(), "cli");
        let d: t::ChangeRequestDetail = parse_pr_view(PR_VIEW.as_bytes()).unwrap().into();
        assert!(!d.head_sha.is_empty() && !d.commits.is_empty());
        let r = parse_releases(
            br#"[{"tagName":"v1.2.0","name":"One two","isDraft":false,"isPrerelease":true,"publishedAt":"2026-12-01T00:00:00Z"}]"#,
            "o/r",
        )
        .unwrap();
        assert_eq!(r[0].url, "https://github.com/o/r/releases/tag/v1.2.0");
        assert!(r[0].prerelease);
    }

    #[test]
    fn empty_output_is_an_empty_list() {
        assert!(parse_pr_list(b"").unwrap().is_empty());
        assert!(parse_pr_list(b"[]\n").unwrap().is_empty());
        assert!(parse_issues(b"  ").unwrap().is_empty());
        assert!(parse_checks(b"").unwrap().is_empty());
        assert!(parse_pr_list(b"not json").is_err());
    }

    #[test]
    fn pr_view_reads_reviews_commits_and_files() {
        let pr = parse_pr_view(PR_VIEW.as_bytes()).unwrap();
        assert_eq!(pr.number, 15330);
        assert!(pr.is_draft);
        assert!(pr.body.contains("Closes #12"));
        assert_eq!(pr.labels[0].name, "enhancement");
        assert_eq!(pr.commits[0].message_headline, "Add a thing");
        assert_eq!(pr.commits[0].authors[0].login, "octo-dev");
        assert_eq!(pr.files[1].path, "docs/b c.md");
        assert_eq!(pr.files[0].additions, 10);
        assert_eq!(pr.latest_reviews[1].state, "CHANGES_REQUESTED");
        let who: Vec<&str> = pr.review_requests.iter().map(|r| r.who()).collect();
        assert_eq!(who, ["carol", "Core"]);
        assert_eq!(pr.base_ref_oid.len(), 40);
    }

    #[test]
    fn checks_buckets() {
        let checks = parse_checks(PR_CHECKS.as_bytes()).unwrap();
        let states: Vec<CheckState> = checks.iter().map(Check::check_state).collect();
        assert_eq!(
            states,
            [
                CheckState::Pass,
                CheckState::Neutral,
                CheckState::Fail,
                CheckState::Pending,
                CheckState::Fail
            ]
        );
        assert_eq!(rollup(states), CheckState::Fail);
        assert_eq!(rollup([]), CheckState::None);
        assert_eq!(
            rollup([CheckState::Neutral, CheckState::Pass]),
            CheckState::Pass
        );
    }

    #[test]
    fn runs_keep_the_newest_per_workflow_for_the_head() {
        let runs = parse_runs(RUN_LIST.as_bytes()).unwrap();
        assert_eq!(runs[0].database_id, 49351058717);
        assert_eq!(runs[0].check_state(), CheckState::Fail);
        assert_eq!(runs[1].check_state(), CheckState::Pending);
        let head = runs_for_head(&runs, "850c8d1c6f400eb0a37e24e90ab64100b6cb12e7");
        assert_eq!(head.len(), 2, "the older commit's run is left out");
        assert!(runs_for_head(&runs, "nope").is_empty());
    }

    #[test]
    fn issues() {
        let issues = parse_issues(ISSUE_LIST.as_bytes()).unwrap();
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].number, 12);
        assert_eq!(issues[0].labels[0].name, "enhancement");
        assert!(issues[1].labels.is_empty());
    }

    #[test]
    fn issue_parents_from_graphql() {
        assert_eq!(
            parse_issue_parents(include_bytes!("fixtures/issue_parents.json")).unwrap(),
            vec![(12, 7)]
        );
        assert!(parse_issue_parents(b"{}").is_err());
    }

    #[test]
    fn auth_login_only_when_signed_in() {
        assert_eq!(
            parse_auth_login(include_bytes!("fixtures/auth_ok.json")).unwrap(),
            Some("me-reviewer".to_string())
        );
        assert_eq!(
            parse_auth_login(include_bytes!("fixtures/auth_none.json")).unwrap(),
            None
        );
        // An account whose token no longer works is not signed in.
        assert_eq!(
            parse_auth_login(include_bytes!("fixtures/auth_failed.json")).unwrap(),
            None
        );
    }

    #[test]
    fn default_branch() {
        assert_eq!(
            parse_default_branch(include_bytes!("fixtures/repo_view.json")).unwrap(),
            "trunk"
        );
    }

    #[test]
    fn a_conversation_is_comments_and_reviews_by_time() {
        let items = parse_timeline(include_bytes!("fixtures/pr_timeline.json")).unwrap();
        let who: Vec<(&str, &t::TimelineKind)> = items
            .iter()
            .map(|i| (i.author.login.as_str(), &i.kind))
            .collect();
        assert_eq!(
            who,
            [
                ("bob", &t::TimelineKind::Comment),
                (
                    "carol",
                    &t::TimelineKind::Review("CHANGES_REQUESTED".into())
                ),
                ("ann", &t::TimelineKind::Comment),
                ("carol", &t::TimelineKind::Review("APPROVED".into())),
            ]
        );
        assert!(items[2].edited);
        assert_eq!(items[0].body, "Looks good, see #12.");
        assert!(parse_timeline(b"").unwrap().is_empty());
        assert!(parse_timeline(b"{").is_err());
    }

    #[test]
    fn an_issue_in_full() {
        let i = parse_issue_view(include_bytes!("fixtures/issue_view.json")).unwrap();
        assert_eq!(i.number, 12);
        assert_eq!(i.state, t::state::OPEN);
        assert_eq!(i.labels, ["bug"]);
        assert_eq!(i.assignees, [t::ForgeUser::new("ann")]);
        assert_eq!(i.author.login, "bob");
        assert_eq!(i.comments.len(), 1);
        assert_eq!(i.comments[0].body, "Can't reproduce.");
        assert!(i.body.starts_with("Steps:"));
    }
}
