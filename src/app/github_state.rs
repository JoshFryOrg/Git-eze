//! What the app last read from GitHub for one repository, and when it may read again. Pure: the
//! reads themselves are started by the workspace (`ui::tab::github`).

use std::time::{Duration, Instant};

use crate::forge::{
    Availability, ChangeRequest as PullRequest, CheckRun as Run, CheckState, Issue,
};

/// How often the open pull requests, issues and checks are read while the window is focused.
pub const INTERVAL: Duration = Duration::from_secs(90);
/// The longest wait after GitHub said its rate limit was reached.
pub const MAX_BACKOFF: Duration = Duration::from_secs(30 * 60);

/// Which pull requests the left panel lists (D8), remembered per repository
/// (`Settings::repos`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PrFilter {
    /// The signed-in account is one of the assignees.
    Assigned,
    /// The signed-in account is asked to review by name (a request to one of its teams is not
    /// matched: gh does not say who is in a team).
    ReviewRequested,
    #[default]
    All,
}

/// The pull requests `filter` keeps for the signed-in `login` (empty when signed out, which
/// matches nothing but All).
pub fn filter_prs<'a>(
    prs: &'a [PullRequest],
    login: &str,
    filter: PrFilter,
) -> Vec<&'a PullRequest> {
    prs.iter()
        .filter(|p| match filter {
            PrFilter::All => true,
            PrFilter::Assigned => p.assigned_to(login),
            PrFilter::ReviewRequested => p.wants_review_from(login),
        })
        .collect()
}

/// Which issues the Issues section shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IssueFilter {
    #[default]
    Open,
    /// The most recently closed, read when chosen.
    Closed,
    /// Open issues the signed-in account wrote or is assigned to.
    Mine,
}

/// The issues `filter` keeps for the signed-in `login` from the open and closed lists.
pub fn filter_issues<'a>(
    open: &'a [Issue],
    closed: &'a [Issue],
    login: &str,
    filter: IssueFilter,
) -> Vec<&'a Issue> {
    match filter {
        IssueFilter::Open => open.iter().collect(),
        IssueFilter::Closed => closed.iter().collect(),
        IssueFilter::Mine => open
            .iter()
            .filter(|i| {
                !login.is_empty()
                    && (i.author.login.eq_ignore_ascii_case(login)
                        || i.assignees
                            .iter()
                            .any(|a| a.login.eq_ignore_ascii_case(login)))
            })
            .collect(),
    }
}

/// A branch, its commit, and whether it is gone from the server.
pub type BranchAsStood = (String, String, bool);

#[derive(Debug, Default)]
pub struct GithubState {
    /// `None` until checked.
    pub availability: Option<Availability>,
    pub prs: Vec<PullRequest>,
    pub issues: Vec<Issue>,
    /// The most recently closed issues; read only while the Closed filter is chosen.
    pub closed_issues: Vec<Issue>,
    /// The repository's labels with their colours, read once when a pull request or issue
    /// opens (for chips and the label picker).
    pub labels: Vec<crate::forge::LabelInfo>,
    /// Who can be assigned or asked to review, read when a picker first needs it.
    pub people: Vec<crate::forge::ForgeUser>,
    /// The labels and people were asked for (so they are read once per repository).
    pub meta_asked: bool,
    /// The repository's default branch: where a new pull request goes by default.
    pub default_branch: Option<String>,
    /// The newest run of each workflow for the checked-out commit.
    pub head_runs: Vec<Run>,
    /// When the lists were last read successfully.
    pub updated: Option<Instant>,
    pub loading: bool,
    /// The last read's error in gh's words (the lists keep their older contents).
    pub error: Option<String>,
    /// The last read did not reach the provider: what is shown stays, said quietly.
    pub offline: bool,
    /// After a read that failed, the app does not start another by itself before this.
    retry_at: Option<Instant>,
    /// GitHub's rate limit was reached: no reads before this.
    pub paused_until: Option<Instant>,
    /// Branches here whose pull request is merged, to offer tidying up after (`git::tidy`).
    pub merged: Vec<crate::git::tidy::Merged>,
    /// The branches asked about already, as they stood ([`GithubState::to_ask`]).
    asked: std::collections::HashSet<BranchAsStood>,
    /// Notifications found by comparing reads (N3b), newest first.
    pub notices: Vec<crate::app::notify::Notice>,
    backoff: Duration,
}

impl GithubState {
    pub fn login(&self) -> Option<&str> {
        match &self.availability {
            Some(Availability::Ready { login }) => Some(login),
            _ => None,
        }
    }

    /// A read may start now: none running, not paused by the rate limit, and either asked for
    /// (`forced`) or the last one is older than [`INTERVAL`].
    pub fn may_read(&self, now: Instant, forced: bool) -> bool {
        if self.loading || self.paused_until.is_some_and(|t| now < t) {
            return false;
        }
        forced
            || self.retry_at.is_none_or(|t| now >= t)
                && self
                    .updated
                    .is_none_or(|u| now.duration_since(u) >= INTERVAL)
    }

    /// A read for notifications may start with no window focused: none running, not paused,
    /// and the last read older than `notify::POLL` (D3).
    pub fn may_poll(&self, now: Instant) -> bool {
        !self.loading
            && self.retry_at.is_none_or(|t| now >= t)
            && self.paused_until.is_none_or(|t| now >= t)
            && self
                .updated
                .is_none_or(|u| now.duration_since(u) >= crate::app::notify::POLL)
    }

    /// The window just gained focus: read again unless the last read is very recent.
    pub fn may_read_on_focus(&self, now: Instant) -> bool {
        !self.loading
            && self.retry_at.is_none_or(|t| now >= t)
            && self.paused_until.is_none_or(|t| now >= t)
            && self
                .updated
                .is_none_or(|u| now.duration_since(u) >= crate::app::notify::ON_FOCUS)
    }

    /// The local branches worth asking whether they were merged: pushed once, no pull request
    /// open now, and either checked out or gone from the server. Each is asked about once as it
    /// stands, a few at a time; one people keep (`develop`) never is.
    pub fn to_ask(&mut self, refs: &[crate::git::refs::Ref]) -> Vec<BranchAsStood> {
        use crate::git::refs::RefKind;
        let open = |b: &str| self.prs.iter().any(|p| p.local_branch() == Some(b));
        // One with a pull request open is asked about again once that is closed.
        self.asked.retain(|(b, _, _)| !open(b));
        let default = self.default_branch.as_deref();
        refs.iter()
            .filter(|r| r.kind == RefKind::Branch && r.upstream.is_some())
            .filter(|r| (r.is_head || r.gone) && !open(&r.name))
            .filter(|r| !crate::git::tidy::is_long_lived(&r.name, default))
            .map(|r| (r.name.clone(), r.target.clone(), r.gone))
            .filter(|key| !self.asked.contains(key))
            .take(5)
            .collect()
    }

    /// The provider answered about these: not asked again as they stand. One it could not be
    /// asked about (offline) stays to be asked.
    pub fn answered(&mut self, branches: Vec<BranchAsStood>) {
        self.asked.extend(branches);
    }

    pub fn read_ok(&mut self, now: Instant) {
        self.updated = Some(now);
        self.error = None;
        self.offline = false;
        self.retry_at = None;
        self.paused_until = None;
        self.backoff = Duration::ZERO;
    }

    /// A read failed with `text` (the provider's words). One that never reached the provider is no
    /// error to show: a computer is often offline for a while.
    pub fn read_failed(&mut self, now: Instant, text: String) {
        self.offline = crate::git::problem::is_offline(&text);
        self.error = (!self.offline).then_some(text);
        self.retry_at = Some(now + INTERVAL);
    }

    /// The rate limit was reached: wait twice as long as last time (from one interval, up to
    /// [`MAX_BACKOFF`]); what was shown stays, with its age.
    pub fn rate_limited(&mut self, now: Instant) {
        self.backoff = (self.backoff * 2).clamp(INTERVAL, MAX_BACKOFF);
        self.paused_until = Some(now + self.backoff);
    }

    /// The open pull request whose head is `branch` here (not from a fork).
    pub fn pr_for_branch(&self, branch: &str) -> Option<&PullRequest> {
        self.prs.iter().find(|p| p.local_branch() == Some(branch))
    }

    /// The checks of commit `id` (N3a, shown on its graph row): an open change request's head,
    /// else the checked-out commit's runs; `None` when neither is known.
    pub fn checks_of(&self, id: &str) -> CheckState {
        if let Some(p) = self.prs.iter().find(|p| p.head_sha == id) {
            return p.checks();
        }
        crate::forge::rollup(
            self.head_runs
                .iter()
                .filter(|r| r.head_sha == id)
                .map(|r| r.check_state()),
        )
    }

    pub fn filtered(&self, filter: PrFilter) -> Vec<&PullRequest> {
        filter_prs(&self.prs, self.login().unwrap_or(""), filter)
    }
}

/// How old the shown data is, rounded for display (the words are in `ui::strings`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Age {
    JustNow,
    Minutes(u64),
    Hours(u64),
}

pub fn age(age: Duration) -> Age {
    match age.as_secs() / 60 {
        0 => Age::JustNow,
        m @ 1..=59 => Age::Minutes(m),
        m => Age::Hours(m / 60),
    }
}

/// The order and depth the Issues section shows `issues` in: each issue's sub-issues right
/// below it, one level deeper; an issue whose parent is not in the list (or has none) at the top
/// level. Returns `(index into issues, depth)`; every issue appears once, even in a cycle.
pub fn issue_tree(issues: &[Issue]) -> Vec<(usize, usize)> {
    let present = |n: u64| issues.iter().any(|i| i.number == n);
    let mut out = Vec::new();
    let mut seen = vec![false; issues.len()];
    fn walk(
        issues: &[Issue],
        ix: usize,
        depth: usize,
        seen: &mut Vec<bool>,
        out: &mut Vec<(usize, usize)>,
    ) {
        if seen[ix] {
            return;
        }
        seen[ix] = true;
        out.push((ix, depth));
        let n = issues[ix].number;
        for (c, child) in issues.iter().enumerate() {
            if child.parent == Some(n) {
                walk(issues, c, depth + 1, seen, out);
            }
        }
    }
    for (ix, i) in issues.iter().enumerate() {
        if !i.parent.is_some_and(present) {
            walk(issues, ix, 0, &mut seen, &mut out);
        }
    }
    // A cycle has no top: show what is left at the top level.
    for ix in 0..issues.len() {
        walk(issues, ix, 0, &mut seen, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn merged_branches_are_asked_about_once_and_kept_ones_never() {
        let branch = |name: &str, is_head, gone| crate::git::refs::Ref {
            kind: crate::git::refs::RefKind::Branch,
            name: name.into(),
            target: "1".into(),
            is_head,
            upstream: Some(format!("origin/{name}")),
            ahead: 0,
            behind: 0,
            gone,
        };
        let mut refs = vec![
            branch("fix", true, false),
            branch("old", false, true),
            branch("elsewhere", false, false),
            branch("develop", false, true),
            branch("stable", false, true),
        ];
        let mut g = GithubState {
            default_branch: Some("stable".into()),
            ..Default::default()
        };
        let names = |asked: &[BranchAsStood]| -> Vec<String> {
            asked.iter().map(|(name, _, _)| name.clone()).collect()
        };
        let ask = g.to_ask(&refs);
        assert_eq!(names(&ask), ["fix", "old"]);
        assert_eq!(g.to_ask(&refs), ask, "no answer yet: asked again");
        g.answered(ask);
        assert!(g.to_ask(&refs).is_empty());
        refs[0].gone = true;
        let again = g.to_ask(&refs);
        assert_eq!(
            names(&again),
            ["fix"],
            "deleted on the server: likely merged"
        );
    }

    #[test]
    fn being_offline_is_no_error_and_keeps_what_was_read() {
        let now = Instant::now();
        let mut g = GithubState::default();
        g.read_ok(now);
        let later = now + INTERVAL;
        g.read_failed(
            later,
            "Post: dial tcp: lookup api.github.com: no such host".into(),
        );
        assert!(g.offline);
        assert_eq!(g.error, None);
        assert!(!g.may_read(later, false), "not again at once");
        assert!(g.may_read(later, true), "unless asked");
        assert!(g.may_read(later + INTERVAL, false));
        g.read_failed(later, "HTTP 500".into());
        assert_eq!((g.offline, g.error.as_deref()), (false, Some("HTTP 500")));
        g.read_ok(later);
        assert_eq!((g.offline, g.error), (false, None));
    }

    #[test]
    fn issue_filters_keep_open_closed_or_mine() {
        use super::{IssueFilter, filter_issues};
        use crate::forge::{ForgeUser, Issue};
        let open = [
            Issue {
                number: 1,
                author: ForgeUser::new("Ann"),
                ..Default::default()
            },
            Issue {
                number: 2,
                assignees: vec![ForgeUser::new("ann")],
                ..Default::default()
            },
            Issue {
                number: 3,
                ..Default::default()
            },
        ];
        let closed = [Issue {
            number: 9,
            ..Default::default()
        }];
        let nums = |v: Vec<&Issue>| v.iter().map(|i| i.number).collect::<Vec<_>>();
        assert_eq!(
            nums(filter_issues(&open, &closed, "ann", IssueFilter::Open)),
            [1, 2, 3]
        );
        assert_eq!(
            nums(filter_issues(&open, &closed, "ann", IssueFilter::Mine)),
            [1, 2]
        );
        assert_eq!(
            nums(filter_issues(&open, &closed, "", IssueFilter::Mine)),
            [0u64; 0]
        );
        assert_eq!(
            nums(filter_issues(&open, &closed, "ann", IssueFilter::Closed)),
            [9]
        );
    }

    #[test]
    fn sub_issues_sit_under_their_parent_and_orphans_at_the_top() {
        use crate::forge::Issue;
        let i = |number, parent| Issue {
            number,
            parent,
            ..Default::default()
        };
        let list = [i(5, Some(1)), i(1, None), i(6, Some(5)), i(9, Some(42))];
        assert_eq!(
            super::issue_tree(&list),
            vec![(1, 0), (0, 1), (2, 2), (3, 0)]
        );
        let cycle = [i(1, Some(2)), i(2, Some(1))];
        assert_eq!(super::issue_tree(&cycle), vec![(0, 0), (1, 1)]);
    }

    use super::*;
    use crate::forge::github::model::{neutral, parse_pr_list};

    fn state() -> GithubState {
        GithubState {
            availability: Some(Availability::Ready {
                login: "me-reviewer".into(),
            }),
            prs: neutral(
                parse_pr_list(include_bytes!("../forge/github/fixtures/pr_list.json")).unwrap(),
            ),
            ..Default::default()
        }
    }

    #[test]
    fn filters_by_the_signed_in_account() {
        let s = state();
        let nums = |f| s.filtered(f).iter().map(|p| p.number).collect::<Vec<_>>();
        assert_eq!(nums(PrFilter::All).len(), 4);
        // Assignees match without regard to case; authorship alone does not count (15299).
        assert_eq!(nums(PrFilter::Assigned), [15330, 15301]);
        assert_eq!(nums(PrFilter::ReviewRequested), [15330]);
        let signed_out = GithubState {
            availability: Some(Availability::SignedOut),
            ..state()
        };
        assert!(signed_out.filtered(PrFilter::Assigned).is_empty());
        assert!(signed_out.filtered(PrFilter::ReviewRequested).is_empty());
        assert_eq!(signed_out.filtered(PrFilter::All).len(), 4);
    }

    #[test]
    fn team_review_requests_are_only_in_all() {
        let prs = neutral(
            parse_pr_list(include_bytes!("../forge/github/fixtures/pr_list.json")).unwrap(),
        );
        // 15341 asks the team cli/cli (name "cli") to review: never matched by name, even for a
        // login equal to the team's name, and an empty login matches no team request.
        for login in ["cli", ""] {
            assert!(
                filter_prs(&prs, login, PrFilter::ReviewRequested)
                    .iter()
                    .all(|p| p.number != 15341)
            );
        }
        assert!(
            filter_prs(&prs, "cli", PrFilter::All)
                .iter()
                .any(|p| p.number == 15341)
        );
    }

    #[test]
    fn the_filter_is_saved_in_kebab_case() {
        #[derive(serde::Serialize, serde::Deserialize)]
        struct W {
            f: PrFilter,
        }
        let text = toml::to_string(&W {
            f: PrFilter::ReviewRequested,
        })
        .unwrap();
        assert_eq!(text.trim(), r#"f = "review-requested""#);
        assert_eq!(
            toml::from_str::<W>(r#"f = "assigned""#).unwrap().f,
            PrFilter::Assigned
        );
    }

    #[test]
    fn branch_badges_skip_forks() {
        let s = state();
        assert_eq!(s.pr_for_branch("mine/pending").unwrap().number, 15299);
        assert!(
            s.pr_for_branch("trunk").is_none(),
            "the fork's trunk is not ours"
        );
        assert!(s.pr_for_branch("nope").is_none());
    }

    #[test]
    fn reads_wait_for_the_interval_and_back_off_on_the_rate_limit() {
        let t0 = Instant::now();
        let mut s = GithubState::default();
        assert!(s.may_read(t0, false), "never read yet");
        s.read_ok(t0);
        assert!(!s.may_read(t0 + Duration::from_secs(10), false));
        assert!(s.may_read(t0 + Duration::from_secs(10), true), "asked for");
        assert!(s.may_read(t0 + INTERVAL, false));
        s.rate_limited(t0);
        assert!(
            !s.may_read(t0 + INTERVAL / 2, true),
            "paused even when asked"
        );
        assert!(s.may_read(t0 + INTERVAL, true));
        s.rate_limited(t0);
        assert_eq!(s.paused_until, Some(t0 + INTERVAL * 2), "doubles");
        for _ in 0..10 {
            s.rate_limited(t0);
        }
        assert_eq!(s.paused_until, Some(t0 + MAX_BACKOFF));
        s.read_ok(t0);
        s.rate_limited(t0);
        assert_eq!(s.paused_until, Some(t0 + INTERVAL), "reset by a good read");
        s.loading = true;
        assert!(!s.may_read(t0 + MAX_BACKOFF, true));
    }

    #[test]
    fn ages() {
        assert_eq!(age(Duration::from_secs(30)), Age::JustNow);
        assert_eq!(age(Duration::from_secs(300)), Age::Minutes(5));
        assert_eq!(age(Duration::from_secs(7300)), Age::Hours(2));
    }

    #[test]
    fn a_commits_checks_come_from_its_change_request_then_the_head_runs() {
        let mut g = GithubState::default();
        g.prs.push(PullRequest {
            head_sha: "aaa".into(),
            checks_state: CheckState::Fail,
            ..Default::default()
        });
        g.head_runs.push(Run {
            head_sha: "bbb".into(),
            state: CheckState::Pass,
            ..Default::default()
        });
        g.head_runs.push(Run {
            head_sha: "bbb".into(),
            state: CheckState::Pending,
            ..Default::default()
        });
        assert_eq!(g.checks_of("aaa"), CheckState::Fail);
        assert_eq!(g.checks_of("bbb"), CheckState::Pending);
        assert_eq!(g.checks_of("ccc"), CheckState::None);
    }
}
