//! What the app last read from GitHub for one repository, and when it may read again. Pure: the
//! reads themselves are started by the workspace (`ui::workspace::github`).

use std::time::{Duration, Instant};

use crate::github::{Availability, Issue, PullRequest, Run};

/// How often the open pull requests, issues and checks are read while the window is focused.
pub const INTERVAL: Duration = Duration::from_secs(90);
/// The longest wait after GitHub said its rate limit was reached.
pub const MAX_BACKOFF: Duration = Duration::from_secs(30 * 60);

/// Which pull requests the left panel lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrFilter {
    /// Opened by the signed-in account.
    Mine,
    /// The signed-in account is asked to review.
    ReviewRequested,
    #[default]
    All,
}

#[derive(Debug, Default)]
pub struct GithubState {
    /// `None` until checked.
    pub availability: Option<Availability>,
    pub prs: Vec<PullRequest>,
    pub issues: Vec<Issue>,
    /// The repository's default branch: where a new pull request goes by default.
    pub default_branch: Option<String>,
    /// The newest run of each workflow for the checked-out commit.
    pub head_runs: Vec<Run>,
    /// When the lists were last read successfully.
    pub updated: Option<Instant>,
    pub loading: bool,
    /// The last read's error in gh's words (the lists keep their older contents).
    pub error: Option<String>,
    /// GitHub's rate limit was reached: no reads before this.
    pub paused_until: Option<Instant>,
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
            || self
                .updated
                .is_none_or(|u| now.duration_since(u) >= INTERVAL)
    }

    pub fn read_ok(&mut self, now: Instant) {
        self.updated = Some(now);
        self.error = None;
        self.paused_until = None;
        self.backoff = Duration::ZERO;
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

    pub fn filtered(&self, filter: PrFilter) -> Vec<&PullRequest> {
        let me = self.login().unwrap_or("");
        self.prs
            .iter()
            .filter(|p| match filter {
                PrFilter::All => true,
                PrFilter::Mine => p.author.login.eq_ignore_ascii_case(me),
                PrFilter::ReviewRequested => p.wants_review_from(me),
            })
            .collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::model::parse_pr_list;

    fn state() -> GithubState {
        GithubState {
            availability: Some(Availability::Ready {
                login: "me-reviewer".into(),
            }),
            prs: parse_pr_list(include_bytes!("../github/fixtures/pr_list.json")).unwrap(),
            ..Default::default()
        }
    }

    #[test]
    fn filters_by_the_signed_in_account() {
        let s = state();
        let nums = |f| s.filtered(f).iter().map(|p| p.number).collect::<Vec<_>>();
        assert_eq!(nums(PrFilter::All).len(), 4);
        assert_eq!(nums(PrFilter::Mine), [15299]);
        assert_eq!(nums(PrFilter::ReviewRequested), [15330]);
        let signed_out = GithubState {
            availability: Some(Availability::SignedOut),
            ..state()
        };
        assert!(signed_out.filtered(PrFilter::Mine).is_empty());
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
}
