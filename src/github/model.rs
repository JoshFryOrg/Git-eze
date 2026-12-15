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

/// A check's outcome, as one value the UI can show with an icon and a word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CheckState {
    /// No checks at all.
    #[default]
    None,
    /// Only skipped or neutral checks.
    Neutral,
    Pass,
    Pending,
    Fail,
}

/// The state of a set of checks: any failure wins, then anything still running, then a pass.
pub fn rollup(states: impl IntoIterator<Item = CheckState>) -> CheckState {
    states.into_iter().max().unwrap_or(CheckState::None)
}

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
}

/// One pull request in full, from `gh pr view --json` (fields in `args::PR_VIEW_FIELDS`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrDetail {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub author: Login,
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
    pub url: String,
    pub updated_at: String,
}

pub fn parse_issues(bytes: &[u8]) -> Result<Vec<Issue>, GitError> {
    parse("gh issue list", bytes)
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
