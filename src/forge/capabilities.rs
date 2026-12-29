//! What a backend can do. The UI asks these, never which provider it is talking to: a missing
//! capability hides its control (or greys it out with the reason).

/// One backend's features. `NONE` is a remote with no provider (plain git).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    /// Change requests can be listed, opened, checked out and commented on.
    pub change_requests: bool,
    /// A change request can be opened as a draft, and marked ready.
    pub drafts: bool,
    /// Approve / request changes.
    pub reviews: bool,
    /// The provider can submit a review asking the author to make changes.
    pub request_changes: bool,
    /// Comments on lines of the diff, and suggested changes (N3a).
    pub inline_comments: bool,
    /// An answer can be added to a thread of comments on a line (N3a).
    pub review_replies: bool,
    /// Comments on lines can be gathered and sent as one review (D4): one notice for the author.
    pub pending_review: bool,
    /// Labels can be added to and taken from change requests and issues.
    pub labels: bool,
    /// People can be assigned and unassigned.
    pub assignees: bool,
    /// Reviewers can be asked by name.
    pub reviewer_requests: bool,
    /// Labels can be given while opening a change request.
    pub new_labels: bool,
    /// People can be assigned while opening a change request.
    pub new_assignees: bool,
    /// Reviewers can be asked while opening a change request.
    pub new_reviewers: bool,
    /// A change request can be closed without merging, and reopened.
    pub close_reopen: bool,
    /// Your own comments can be edited.
    pub edit_comments: bool,
    /// Merge, squash and rebase from the app.
    pub merge: bool,
    /// CI results for a commit or change request.
    pub checks: bool,
    /// Failed CI jobs can be run again.
    pub check_reruns: bool,
    pub issues: bool,
    /// A CI run's jobs and their logs can be read into the app.
    pub run_logs: bool,
    /// A CI run still going can be stopped.
    pub cancel_runs: bool,
    /// A whole CI run can be started again (not just its failed jobs).
    pub rerun_all: bool,
    /// A CI run can be started by hand on a branch or tag, with the values it asks for.
    pub start_runs: bool,
    /// A change request's conversation (comments and reviews) can be read into the app.
    pub timeline: bool,
    /// An issue opens in the app: read with its comments, commented on, closed, reopened and
    /// created.
    pub issue_view: bool,
    /// The repository can be copied to the signed-in account.
    pub fork: bool,
    /// The provider has its own accounts that the app can sign in to (through its CLI).
    pub accounts: bool,
    /// Provider API authentication reuses git's repository-local saved login.
    pub git_credentials: bool,
    pub releases: bool,
    /// The app can sign in by pasting a token, handed to the CLI on standard input.
    pub token_signin: bool,
    /// The CLI has a browser sign-in flow the app can start.
    pub browser_signin: bool,
    /// More than one app account may sign in to the same host. glab keeps one token per host in
    /// the system keyring, shared by every config folder, so GitLab allows one (plan D5, B).
    pub many_accounts_per_host: bool,
}

impl Capabilities {
    pub const NONE: Capabilities = Capabilities {
        change_requests: false,
        drafts: false,
        reviews: false,
        request_changes: false,
        inline_comments: false,
        review_replies: false,
        pending_review: false,
        labels: false,
        assignees: false,
        reviewer_requests: false,
        new_labels: false,
        new_assignees: false,
        new_reviewers: false,
        close_reopen: false,
        edit_comments: false,
        merge: false,
        checks: false,
        check_reruns: false,
        issues: false,
        run_logs: false,
        cancel_runs: false,
        rerun_all: false,
        start_runs: false,
        timeline: false,
        issue_view: false,
        fork: false,
        accounts: false,
        git_credentials: false,
        releases: false,
        token_signin: false,
        browser_signin: false,
        many_accounts_per_host: false,
    };
    pub const ALL: Capabilities = Capabilities {
        change_requests: true,
        drafts: true,
        reviews: true,
        request_changes: true,
        inline_comments: true,
        review_replies: true,
        pending_review: true,
        labels: true,
        assignees: true,
        reviewer_requests: true,
        new_labels: true,
        new_assignees: true,
        new_reviewers: true,
        close_reopen: true,
        edit_comments: true,
        merge: true,
        checks: true,
        check_reruns: true,
        issues: true,
        run_logs: true,
        cancel_runs: true,
        rerun_all: true,
        start_runs: true,
        timeline: true,
        issue_view: true,
        fork: true,
        accounts: true,
        git_credentials: false,
        releases: true,
        token_signin: true,
        browser_signin: true,
        many_accounts_per_host: true,
    };

    /// Any provider feature at all: false means the UI shows git features only.
    pub fn any(&self) -> bool {
        *self != Self::NONE
    }
}

#[cfg(test)]
mod tests {
    use crate::forge::ForgeKind;

    #[test]
    fn gitlab_allows_approval_but_hides_request_changes() {
        let caps = ForgeKind::GitLab.capabilities();
        assert!(caps.reviews);
        assert!(!caps.request_changes);
        assert!(ForgeKind::GitHub.capabilities().request_changes);
    }

    /// The table of what each provider takes while opening a change request: the dialog shows
    /// only these boxes, so a typed value is never dropped without a word.
    #[test]
    fn new_change_request_fields_match_what_each_backend_sends() {
        let table = [
            (ForgeKind::GitHub, true, true, true),
            (ForgeKind::GitLab, true, true, true),
            (ForgeKind::AzureDevOps, true, false, true),
            (ForgeKind::Gitea, true, true, false),
            (ForgeKind::Bitbucket, false, false, true),
            (ForgeKind::Plain, false, false, false),
        ];
        for (kind, labels, assignees, reviewers) in table {
            let c = kind.capabilities();
            assert_eq!(
                (c.new_labels, c.new_assignees, c.new_reviewers),
                (labels, assignees, reviewers),
                "{kind:?}"
            );
        }
    }

    /// The whole provider matrix in one place: what each backend offers in the pull request
    /// and issue views. A change to a backend's capabilities changes this table on purpose.
    #[test]
    fn the_provider_matrix() {
        let row = |k: ForgeKind| {
            let c = k.capabilities();
            [
                c.change_requests,
                c.timeline,
                c.inline_comments,
                c.review_replies,
                c.reviews,
                c.request_changes,
                c.pending_review,
                c.merge,
                c.drafts,
                c.close_reopen,
                c.labels,
                c.assignees,
                c.reviewer_requests,
                c.run_logs,
                c.check_reruns,
                c.cancel_runs,
                c.issue_view,
                c.start_runs,
                c.fork,
            ]
            .map(|b| if b { 'Y' } else { '.' })
            .iter()
            .collect::<String>()
        };
        // Columns: change requests, timeline, line comments, replies, reviews, request changes,
        // pending review, merge, drafts, close/reopen, labels, assignees, reviewers, run logs,
        // re-runs, cancel runs, issue view, start runs, fork.
        assert_eq!(row(ForgeKind::GitHub), "YYYYYYYYYYYYYYYYYYY");
        assert_eq!(row(ForgeKind::GitLab), "YYYYY.YYYYYYYYYYYY.");
        assert_eq!(row(ForgeKind::AzureDevOps), "Y.YYYY.YY..........");
        assert_eq!(row(ForgeKind::Gitea), "YYY.YYYYY.......Y..");
        assert_eq!(row(ForgeKind::Bitbucket), "Y...YY.YY..........");
        assert_eq!(row(ForgeKind::Plain), "...................");
    }
}
