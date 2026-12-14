//! State for one open repository: what was last read from git, and the loads in flight.

use std::collections::HashMap;
use std::sync::Arc;

use crate::git::diff::ChangedFile;
use crate::git::history::InProgress;
use crate::git::hooks::Hooks;
use crate::git::log::Commit;
use crate::git::reflog::{Action, NoUndo, Plan};
use crate::git::refs::{Ref, RefKind};
use crate::git::repo::Repo;
use crate::git::stash::Stash;
use crate::git::status::Status;
use crate::graph::{Layout, Row};

/// Commits fetched per page of the graph.
pub const PAGE: usize = 1_000;

/// What the right-hand pane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    WorkingTree,
    Commit(usize),
}

pub struct RepoState {
    pub repo: Repo,
    pub status: Option<Status>,
    pub refs: Vec<Ref>,
    pub refs_by_target: Arc<HashMap<String, Vec<Ref>>>,
    /// Configured remote names (`git remote`), to group remote branches in the left panel.
    pub remotes: Vec<String>,
    /// The default remote's tag names, from `git ls-remote --tags` after a fetch (`None` before).
    pub remote_tags: Option<std::collections::HashSet<String>>,
    /// Remote name -> the GitHub account that owns it (for the remote's picture).
    pub remote_owners: HashMap<String, String>,
    pub commits: Vec<Commit>,
    pub rows: Vec<Row>,
    layout: Layout,
    /// More commits may exist beyond the last page.
    pub more: bool,
    pub loading_page: bool,
    pub refreshing: bool,
    /// The first page was slow and the repo has no commit-graph file: suggest writing one.
    pub suggest_commit_graph: bool,
    pub selection: Selection,
    pub error: Option<String>,
    /// `owner/repo` when origin is on GitHub (for author pictures and, later, pull requests).
    pub github_repo: Option<String>,
    /// The selected commit's full message, once loaded: (commit id, message).
    pub commit_message: Option<(String, String)>,
    /// The selected commit's changed files, once loaded: (commit id, files).
    pub commit_files: Option<(String, Vec<ChangedFile>)>,
    /// Commits git listed for the graph so far, stash bookkeeping commits included (the next
    /// page's `--skip`).
    pub listed: usize,
    pub stashes: Vec<Stash>,
    /// The operation git has paused (conflicts, or waiting to continue).
    pub in_progress: Option<InProgress>,
    /// What Undo would do now, read from HEAD's reflog.
    pub undo: Result<Plan, NoUndo>,
    /// Undo would take away a commit that is already pushed: the app never does that.
    pub undo_pushed: bool,
    /// Undos that can be redone, newest last.
    pub redo: Vec<Redo>,
    /// The hooks git runs here (read-only list).
    pub hooks: Hooks,
    /// The selected commit compared with the working tree, once loaded: (commit id, files).
    pub compare: Option<(String, Vec<ChangedFile>)>,
    /// Files resolved in the app while conflicts are open, which can be put back in conflict
    /// until the operation is continued.
    pub resolved: Vec<String>,
    /// The merge tool set in git config (`merge.tool`), if any.
    pub merge_tool: Option<String>,
    /// Pull requests, issues and checks read through `gh`.
    pub github: crate::app::github_state::GithubState,
    /// What the graph walks and shows (only some branches, hidden branches, author and dates).
    pub walk: crate::git::log::Walk,
    /// Every worktree of the repository, the main one first.
    pub worktrees: Vec<crate::git::worktree::Worktree>,
    /// Changed-file counts of the other worktrees, by folder.
    pub worktree_changes: HashMap<std::path::PathBuf, usize>,
    pub submodules: Vec<crate::git::submodule::Submodule>,
    pub lfs: LfsState,
}

/// What the app knows about Git LFS in this repository.
#[derive(Clone, Debug, Default)]
pub struct LfsState {
    /// `.gitattributes` sends some files through LFS.
    pub used: bool,
    /// `git lfs version` when git-lfs is installed (read only when `used`).
    pub version: Option<String>,
    /// Git runs the LFS filter here (`filter.lfs.process` is set).
    pub ready: bool,
    /// The patterns tracked with LFS, from `.gitattributes`.
    pub patterns: Vec<String>,
    /// Paths stored with LFS at HEAD.
    pub files: std::collections::HashSet<String>,
    /// Locks, once read (a network call, only on request): path -> lock.
    pub locks: Option<Result<HashMap<String, crate::git::lfs::Lock>, String>>,
}

impl RepoState {
    /// The worktree other than this one holding `branch`, if any.
    pub fn held_elsewhere(&self, branch: &str) -> Option<&crate::git::worktree::Worktree> {
        crate::git::worktree::held_elsewhere(&self.worktrees, branch, &self.repo.root)
    }
}

/// An undo that can be redone: carrying out `action` puts HEAD back where it was, as long as HEAD
/// is still where the undo left it (`after`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Redo {
    pub action: Action,
    /// What was undone, in git's words.
    pub what: String,
    pub after: String,
}

impl RepoState {
    pub fn new(repo: Repo) -> Self {
        Self {
            repo,
            status: None,
            refs: Vec::new(),
            refs_by_target: Arc::default(),
            remotes: Vec::new(),
            remote_tags: None,
            remote_owners: HashMap::new(),
            commits: Vec::new(),
            rows: Vec::new(),
            layout: Layout::new(),
            more: true,
            loading_page: false,
            refreshing: false,
            suggest_commit_graph: false,
            selection: Selection::WorkingTree,
            error: None,
            github_repo: None,
            commit_message: None,
            commit_files: None,
            listed: 0,
            stashes: Vec::new(),
            in_progress: None,
            undo: Err(NoUndo::Nothing),
            undo_pushed: false,
            redo: Vec::new(),
            hooks: Hooks::default(),
            compare: None,
            resolved: Vec::new(),
            merge_tool: None,
            github: Default::default(),
            walk: Default::default(),
            worktrees: Vec::new(),
            worktree_changes: HashMap::new(),
            submodules: Vec::new(),
            lfs: LfsState::default(),
        }
    }

    /// Replaces the graph from a fresh first page (after a refresh). `listed` is how many commits
    /// git listed for it, before stash bookkeeping commits were hidden.
    pub fn reset_graph(&mut self, commits: Vec<Commit>, listed: usize) {
        self.layout = Layout::new();
        self.commits.clear();
        self.rows.clear();
        self.listed = 0;
        self.more = true;
        if let Selection::Commit(_) = self.selection {
            self.selection = Selection::WorkingTree;
        }
        self.append_page(commits, listed);
    }

    pub fn append_page(&mut self, commits: Vec<Commit>, listed: usize) {
        self.more = listed == PAGE;
        self.listed += listed;
        let rows = self.layout.push(
            commits
                .iter()
                .map(|c| (c.id.as_str(), c.parents.as_slice())),
        );
        self.rows.extend(rows);
        self.commits.extend(commits);
    }

    /// Sets the refs and stashes; the stashes become refs too, so the graph labels them.
    pub fn set_refs(&mut self, mut refs: Vec<Ref>, stashes: Vec<Stash>) {
        refs.extend(stashes.iter().map(crate::git::refs::stash_ref));
        self.refs_by_target = Arc::new(crate::git::refs::by_target(&refs));
        self.refs = refs;
        self.stashes = stashes;
    }

    /// The redo that applies now: the newest, while HEAD is still where its undo left it.
    pub fn current_redo(&self) -> Option<&Redo> {
        let head = self.status.as_ref()?.branch.oid.as_deref()?;
        self.redo.last().filter(|r| r.after == head)
    }

    pub fn refs_of(&self, kind: RefKind) -> impl Iterator<Item = &Ref> {
        self.refs.iter().filter(move |r| r.kind == kind)
    }

    /// `origin` when configured, otherwise the first remote.
    pub fn default_remote(&self) -> Option<String> {
        self.remotes
            .iter()
            .find(|r| *r == "origin")
            .or(self.remotes.first())
            .cloned()
    }

    pub fn selected_commit(&self) -> Option<&Commit> {
        match self.selection {
            Selection::Commit(i) => self.commits.get(i),
            Selection::WorkingTree => None,
        }
    }

    /// Selects the next (`delta = 1`) or previous (`-1`) row; the working tree sits above row 0.
    pub fn move_selection(&mut self, delta: isize) {
        let current: isize = match self.selection {
            Selection::WorkingTree => -1,
            Selection::Commit(i) => i as isize,
        };
        let last = self.commits.len() as isize - 1;
        let next = (current + delta).clamp(-1, last);
        self.selection = if next < 0 {
            Selection::WorkingTree
        } else {
            Selection::Commit(next as usize)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::CommandLog;

    fn commit(id: &str, parents: &[&str]) -> Commit {
        Commit {
            id: id.repeat(40),
            parents: parents.iter().map(|p| p.repeat(40)).collect(),
            author_name: "A".into(),
            author_email: "a@x".into(),
            author_time: 0,
            subject: id.into(),
        }
    }

    fn state() -> RepoState {
        let log = CommandLog::default();
        RepoState::new(Repo {
            root: ".".into(),
            git: crate::git::Runner::new("git", ".", log),
            bare: false,
        })
    }

    #[test]
    fn selection_moves_between_working_tree_and_commits() {
        let mut s = state();
        s.reset_graph(vec![commit("b", &["a"]), commit("a", &[])], 2);
        assert!(!s.more, "a short page means the end");
        s.move_selection(1);
        assert_eq!(s.selection, Selection::Commit(0));
        s.move_selection(5);
        assert_eq!(s.selection, Selection::Commit(1));
        s.move_selection(-9);
        assert_eq!(s.selection, Selection::WorkingTree);
        assert_eq!(s.rows.len(), 2);
    }
}
