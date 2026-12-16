//! Next-step suggestions (N2e): from what the repository's state is now to the commands worth
//! doing next. Pure, so the palette, the command line and the tests read the same list.

use crate::git::history::InProgress;
use crate::git::status::{FileState, Status};

/// What the suggestions are read from: a few facts about the repository, nothing more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// The operation git has paused, if any.
    pub in_progress: Option<InProgress>,
    /// Files still in conflict.
    pub conflicts: usize,
    /// HEAD names a commit, not a branch.
    pub detached: bool,
    /// The current branch has an upstream.
    pub upstream: bool,
    pub ahead: u32,
    pub behind: u32,
    /// Files with staged changes.
    pub staged: usize,
    /// Files with changes not staged (untracked included).
    pub unstaged: usize,
}

impl Facts {
    /// The facts a status (and the paused operation) give.
    pub fn read(status: &Status, in_progress: Option<InProgress>) -> Self {
        let mut f = Facts {
            in_progress,
            detached: status.branch.head.is_none() && status.branch.oid.is_some(),
            upstream: status.branch.upstream.is_some(),
            ahead: status.branch.ahead,
            behind: status.branch.behind,
            ..Facts::default()
        };
        for file in &status.files {
            match &file.state {
                FileState::Conflicted { .. } => f.conflicts += 1,
                FileState::Untracked => f.unstaged += 1,
                FileState::Ignored => {}
                FileState::Tracked { index, worktree } => {
                    use crate::git::status::Change::Unmodified;
                    if *index != Unmodified {
                        f.staged += 1;
                    }
                    if *worktree != Unmodified {
                        f.unstaged += 1;
                    }
                }
            }
        }
        f
    }
}

/// One next step. Each names the palette command that does it ([`Suggestion::command_id`]) and
/// the `git-eze-cli` words ([`Suggestion::cli`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suggestion {
    /// Conflicts are open: resolve the next file.
    OpenResolver,
    /// The paused operation can go on.
    Continue,
    /// Give up the paused operation.
    Abort,
    /// HEAD is detached: keep this work on a branch.
    CreateBranchHere,
    /// Staged changes are waiting.
    Commit,
    /// The remote has commits this branch lacks.
    Pull,
    /// This branch has commits the remote lacks (or no upstream yet).
    Push,
}

impl Suggestion {
    /// The keymap command id that carries it out.
    pub fn command_id(self) -> &'static str {
        match self {
            Suggestion::OpenResolver => "open-resolver",
            Suggestion::Continue => "continue-operation",
            Suggestion::Abort => "abort-operation",
            Suggestion::CreateBranchHere => "new-branch",
            Suggestion::Commit => "commit-staged",
            Suggestion::Pull => "pull",
            Suggestion::Push => "push",
        }
    }

    /// The command line that does the same.
    pub fn cli(self) -> &'static str {
        match self {
            Suggestion::OpenResolver => "conflict list",
            Suggestion::Continue => "continue",
            Suggestion::Abort => "abort --yes",
            Suggestion::CreateBranchHere => "branch create NAME",
            Suggestion::Commit => "commit -m MESSAGE",
            Suggestion::Pull => "pull",
            Suggestion::Push => "push",
        }
    }

    /// A stable kebab-case name for `--json`.
    pub fn id(self) -> &'static str {
        match self {
            Suggestion::OpenResolver => "resolve",
            Suggestion::Continue => "continue",
            Suggestion::Abort => "abort",
            Suggestion::CreateBranchHere => "create-branch",
            Suggestion::Commit => "commit",
            Suggestion::Pull => "pull",
            Suggestion::Push => "push",
        }
    }
}

/// The next steps, most pressing first. A paused operation hides everyday steps: pulling or
/// pushing in the middle of a rebase only makes it harder.
pub fn suggestions(f: &Facts) -> Vec<Suggestion> {
    let mut out = Vec::new();
    if f.conflicts > 0 {
        out.push(Suggestion::OpenResolver);
    }
    if f.in_progress.is_some() {
        if f.conflicts == 0 {
            out.push(Suggestion::Continue);
        }
        out.push(Suggestion::Abort);
        return out;
    }
    if f.conflicts > 0 {
        // Conflicts from a stash pop: nothing else until they are resolved.
        return out;
    }
    if f.detached {
        out.push(Suggestion::CreateBranchHere);
    }
    if f.staged > 0 {
        out.push(Suggestion::Commit);
    }
    if !f.detached {
        if f.behind > 0 {
            out.push(Suggestion::Pull);
        }
        if f.ahead > 0 && f.behind == 0 {
            out.push(Suggestion::Push);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::status::{BranchInfo, Change, FileEntry};

    fn on_branch() -> Facts {
        Facts {
            upstream: true,
            ..Facts::default()
        }
    }

    #[test]
    fn a_clean_branch_in_step_with_its_remote_suggests_nothing() {
        assert!(suggestions(&on_branch()).is_empty());
    }

    #[test]
    fn behind_suggests_pull_and_ahead_push() {
        let behind = Facts {
            behind: 2,
            ..on_branch()
        };
        assert_eq!(suggestions(&behind), vec![Suggestion::Pull]);
        let ahead = Facts {
            ahead: 1,
            ..on_branch()
        };
        assert_eq!(suggestions(&ahead), vec![Suggestion::Push]);
        // Diverged: pull first; a push would be refused anyway.
        let both = Facts {
            ahead: 1,
            behind: 1,
            ..on_branch()
        };
        assert_eq!(suggestions(&both), vec![Suggestion::Pull]);
    }

    #[test]
    fn conflicts_in_a_paused_operation_offer_the_resolver_and_abort_only() {
        let f = Facts {
            in_progress: Some(InProgress::Rebase),
            conflicts: 2,
            behind: 3,
            staged: 1,
            ..on_branch()
        };
        assert_eq!(
            suggestions(&f),
            vec![Suggestion::OpenResolver, Suggestion::Abort]
        );
    }

    #[test]
    fn a_paused_operation_without_conflicts_offers_continue_and_abort() {
        let f = Facts {
            in_progress: Some(InProgress::CherryPick),
            ..on_branch()
        };
        assert_eq!(
            suggestions(&f),
            vec![Suggestion::Continue, Suggestion::Abort]
        );
    }

    #[test]
    fn stash_conflicts_offer_only_the_resolver() {
        let f = Facts {
            conflicts: 1,
            ahead: 1,
            ..on_branch()
        };
        assert_eq!(suggestions(&f), vec![Suggestion::OpenResolver]);
    }

    #[test]
    fn detached_head_offers_a_branch_and_never_pull_or_push() {
        let f = Facts {
            detached: true,
            upstream: false,
            staged: 1,
            ..Facts::default()
        };
        assert_eq!(
            suggestions(&f),
            vec![Suggestion::CreateBranchHere, Suggestion::Commit]
        );
    }

    #[test]
    fn facts_are_read_from_a_status() {
        let st = Status {
            branch: BranchInfo {
                oid: Some("abc".into()),
                head: None,
                upstream: None,
                ahead: 0,
                behind: 0,
            },
            files: vec![
                FileEntry {
                    path: "a".into(),
                    orig_path: None,
                    state: FileState::Tracked {
                        index: Change::Modified,
                        worktree: Change::Modified,
                    },
                },
                FileEntry {
                    path: "b".into(),
                    orig_path: None,
                    state: FileState::Conflicted { code: "UU".into() },
                },
                FileEntry {
                    path: "c".into(),
                    orig_path: None,
                    state: FileState::Untracked,
                },
            ],
            ..Status::default()
        };
        let f = Facts::read(&st, Some(InProgress::Merge));
        assert!(f.detached);
        assert_eq!((f.staged, f.unstaged, f.conflicts), (1, 2, 1));
        assert_eq!(f.in_progress, Some(InProgress::Merge));
    }

    #[test]
    fn every_suggestion_names_a_palette_command() {
        let ids: Vec<&str> = crate::ui::keymap::commands().iter().map(|c| c.id).collect();
        for s in [
            Suggestion::OpenResolver,
            Suggestion::Continue,
            Suggestion::Abort,
            Suggestion::CreateBranchHere,
            Suggestion::Commit,
            Suggestion::Pull,
            Suggestion::Push,
        ] {
            assert!(ids.contains(&s.command_id()), "{:?}", s);
        }
    }
}
