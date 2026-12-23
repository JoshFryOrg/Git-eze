//! The fine-grained token permissions each Git-eze feature needs (phase 15b): one table, so the
//! Accounts page's checklist, its copyable text and the docs never disagree; and the reading of a
//! refused write (git's 403, gh's "Resource not accessible by personal access token") so a
//! read-only token gets a plain message instead of a raw error.
//!
//! Checked against GitHub's "Permissions required for fine-grained personal access tokens" and
//! the gh commands the app runs (2026-12-15). Fine-grained tokens cannot call the Checks API, so
//! check runs made by other apps may not show; workflow runs (Actions) and commit statuses do.

/// One repository permission of a fine-grained token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Permission {
    Metadata,
    Contents,
    PullRequests,
    Issues,
    Actions,
    CommitStatuses,
}

impl Permission {
    /// The name on GitHub's token page.
    pub fn name(self) -> &'static str {
        match self {
            Permission::Metadata => "Metadata",
            Permission::Contents => "Contents",
            Permission::PullRequests => "Pull requests",
            Permission::Issues => "Issues",
            Permission::Actions => "Actions",
            Permission::CommitStatuses => "Commit statuses",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    Read,
    ReadWrite,
}

impl Access {
    pub fn name(self) -> &'static str {
        match self {
            Access::Read => "Read-only",
            Access::ReadWrite => "Read and write",
        }
    }
}

/// What the user wants Git-eze to do with this token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    Browse,
    Push,
    ViewPulls,
    WritePulls,
    ReadIssues,
    WriteIssues,
    Checks,
    /// Start CI runs, run them again, stop them.
    Runs,
    Updates,
}

/// Every feature, in the checklist's order.
pub const FEATURES: [Feature; 9] = [
    Feature::Browse,
    Feature::Push,
    Feature::ViewPulls,
    Feature::WritePulls,
    Feature::ReadIssues,
    Feature::WriteIssues,
    Feature::Checks,
    Feature::Runs,
    Feature::Updates,
];

/// The "Read only" preset: browse, fetch and pull, and view pull requests.
pub const READ_ONLY: [Feature; 2] = [Feature::Browse, Feature::ViewPulls];

/// The usual set: everything but issues, starting CI runs and updates.
pub const READ_WRITE: [Feature; 5] = [
    Feature::Browse,
    Feature::Push,
    Feature::ViewPulls,
    Feature::WritePulls,
    Feature::Checks,
];

/// The permissions one feature needs.
pub fn needs(f: Feature) -> &'static [(Permission, Access)] {
    use Access::*;
    use Permission::*;
    match f {
        Feature::Browse => &[(Contents, Read)],
        Feature::Push => &[(Contents, ReadWrite)],
        Feature::ViewPulls => &[(PullRequests, Read)],
        Feature::WritePulls => &[(PullRequests, ReadWrite)],
        Feature::ReadIssues => &[(Issues, Read)],
        Feature::WriteIssues => &[(Issues, ReadWrite)],
        Feature::Checks => &[(Actions, Read), (CommitStatuses, Read)],
        Feature::Runs => &[(Actions, ReadWrite)],
        // Release downloads of the repository the app updates from.
        Feature::Updates => &[(Contents, Read)],
    }
}

/// The smallest set for `features`: Metadata (always included by GitHub) plus each permission at
/// the highest access any feature needs, in the token page's order.
pub fn minimum(features: &[Feature]) -> Vec<(Permission, Access)> {
    let mut out: Vec<(Permission, Access)> = vec![(Permission::Metadata, Access::Read)];
    for f in features {
        for &(p, a) in needs(*f) {
            match out.iter_mut().find(|(q, _)| *q == p) {
                Some(e) => e.1 = e.1.max(a),
                None => out.push((p, a)),
            }
        }
    }
    out.sort_by_key(|e| e.0);
    out
}

/// The set as text to copy: one `Name: Access` line each.
pub fn as_text(set: &[(Permission, Access)]) -> String {
    set.iter()
        .map(|(p, a)| format!("{}: {}", p.name(), a.name()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A write GitHub refused because the token lacks a permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A push: needs Contents read and write.
    Push,
    /// A pull request action: needs Pull requests read and write.
    PullRequest,
    /// An issue action: needs Issues read and write.
    Issue,
    /// Starting a CI run: needs Actions read and write.
    Run,
    /// Some other write the token may not make.
    Other,
}

impl Refusal {
    /// The permission that would allow it, when known.
    pub fn needs(self) -> Option<(Permission, Access)> {
        match self {
            Refusal::Push => Some((Permission::Contents, Access::ReadWrite)),
            Refusal::PullRequest => Some((Permission::PullRequests, Access::ReadWrite)),
            Refusal::Issue => Some((Permission::Issues, Access::ReadWrite)),
            Refusal::Run => Some((Permission::Actions, Access::ReadWrite)),
            Refusal::Other => None,
        }
    }
}

/// Reads git's or gh's error output (the runner sets `LC_ALL=C`): `Some` when GitHub refused the
/// write for want of a permission, `None` for anything else (a rejected push, a network error).
pub fn refusal(stderr: &str) -> Option<Refusal> {
    let s = stderr.to_ascii_lowercase();
    let gh = s.contains("resource not accessible by personal access token")
        || s.contains("resource not accessible by integration");
    let git = (s.contains("permission to") && s.contains("denied to"))
        || s.contains("the requested url returned error: 403");
    if git && !gh {
        return Some(Refusal::Push);
    }
    if !gh {
        return None;
    }
    Some(
        if s.contains("pullrequest") || s.contains("/pulls") || s.contains("pull request") {
            Refusal::PullRequest
        } else if s.contains("/issues") || s.contains("issue") {
            Refusal::Issue
        } else {
            Refusal::Other
        },
    )
}

/// [`refusal`] of a failed command: `gh api` does not say what was refused, so the command does.
pub fn refusal_of(command: &str, stderr: &str) -> Option<Refusal> {
    match refusal(stderr)? {
        Refusal::Other if command.contains("/dispatches") => Some(Refusal::Run),
        other => Some(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_preset_is_contents_and_pull_requests_read() {
        assert_eq!(
            as_text(&minimum(&READ_ONLY)),
            "Metadata: Read-only\nContents: Read-only\nPull requests: Read-only"
        );
    }

    #[test]
    fn the_highest_access_wins_and_metadata_is_always_there() {
        assert_eq!(minimum(&[]), vec![(Permission::Metadata, Access::Read)]);
        let m = minimum(&[Feature::Browse, Feature::Push, Feature::Updates]);
        assert_eq!(
            m,
            vec![
                (Permission::Metadata, Access::Read),
                (Permission::Contents, Access::ReadWrite)
            ]
        );
        let all = minimum(&FEATURES);
        assert_eq!(all.len(), 6);
        assert!(all.contains(&(Permission::Issues, Access::ReadWrite)));
        assert!(all.contains(&(Permission::Actions, Access::ReadWrite)));
        assert!(all.contains(&(Permission::CommitStatuses, Access::Read)));
        let rw = as_text(&minimum(&READ_WRITE));
        assert!(rw.contains("Contents: Read and write"));
        assert!(rw.contains("Pull requests: Read and write"));
        assert!(rw.contains("Actions: Read-only"));
    }

    #[test]
    fn refusals_are_read_from_git_and_gh_output() {
        let f = |n: &str| match n {
            "git-push-403" => include_str!("fixtures/refusals/git-push-403.txt"),
            "gh-pr-create" => include_str!("fixtures/refusals/gh-pr-create.txt"),
            "gh-pr-merge" => include_str!("fixtures/refusals/gh-pr-merge.txt"),
            "gh-issue-comment" => include_str!("fixtures/refusals/gh-issue-comment.txt"),
            _ => include_str!("fixtures/refusals/git-push-rejected.txt"),
        };
        assert_eq!(refusal(f("git-push-403")), Some(Refusal::Push));
        assert_eq!(refusal(f("gh-pr-create")), Some(Refusal::PullRequest));
        assert_eq!(refusal(f("gh-pr-merge")), Some(Refusal::PullRequest));
        assert_eq!(refusal(f("gh-issue-comment")), Some(Refusal::Issue));
        assert_eq!(
            refusal(f("rejected")),
            None,
            "a rejected push is not a permission"
        );
        assert_eq!(refusal("fatal: could not resolve host"), None);
        assert_eq!(
            refusal(
                "HTTP 403: Resource not accessible by personal access token (https://api.github.com/repos/o/r/releases)"
            ),
            Some(Refusal::Other)
        );
        let api = include_str!("fixtures/refusals/gh-api-dispatch.txt");
        assert_eq!(refusal(api), Some(Refusal::Other));
        let start = "gh api repos/o/r/actions/workflows/1/dispatches -X POST";
        assert_eq!(refusal_of(start, api), Some(Refusal::Run));
        assert_eq!(
            Refusal::Run.needs(),
            Some((Permission::Actions, Access::ReadWrite))
        );
        assert_eq!(refusal_of(start, "HTTP 422"), None);
        assert_eq!(
            Refusal::Push.needs(),
            Some((Permission::Contents, Access::ReadWrite))
        );
    }
}
