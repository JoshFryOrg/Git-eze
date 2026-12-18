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

/// The automatic commit-graph write for a slow repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Speedup {
    #[default]
    Idle,
    Running,
    /// Finished: "History will now load faster" shows until the next refresh after a while.
    Done,
    /// Git refused: its stderr, and the copy-the-command suggestion stays.
    Failed(String),
    /// Not allowed here (bare, read-only, an operation in progress): only the suggestion.
    Skipped,
}

pub struct RepoState {
    pub repo: Repo,
    pub status: Option<Status>,
    pub refs: Vec<Ref>,
    /// Stack metadata read off the UI thread from repository-local git config.
    pub stacks: Vec<crate::git::stack::Stack>,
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
    /// How many commits the whole graph lists (`git rev-list --count`), read with the first
    /// page when there is more than one, so the list and its scrollbar span all of history.
    pub total: Option<usize>,
    pub loading_page: bool,
    pub refreshing: bool,
    /// The first page was slow and the repo has no commit-graph file: suggest writing one.
    pub suggest_commit_graph: bool,
    /// Writing the commit-graph cache by itself (`Settings::auto_commit_graph`).
    pub speedup: Speedup,
    pub selection: Selection,
    pub error: Option<String>,
    /// `owner/repo` when origin is on GitHub (for author pictures and, later, pull requests).
    pub github_repo: Option<String>,
    /// The forge origin is on (plain git until read, and when there is no provider).
    pub forge: crate::forge::RemoteForge,
    /// Every remote's forge, by remote name (a provider per remote).
    pub remote_forges: Vec<(String, crate::forge::RemoteForge)>,
    /// The selected commit's full message, once loaded: (commit id, message).
    pub commit_message: Option<(String, String)>,
    /// Commits' signatures as git verified them (N3d), by id: the mark and the signer.
    pub sigs: std::collections::HashMap<String, (crate::git::signing::Sig, String)>,
    /// The selected commit's changed files, once loaded: (commit id, files).
    pub commit_files: Option<(String, Vec<ChangedFile>)>,
    /// Commits git listed for the graph so far, stash bookkeeping commits included (the next
    /// page's `--skip`).
    pub listed: usize,
    pub stashes: Vec<Stash>,
    /// The operation git has paused (conflicts, or waiting to continue).
    pub in_progress: Option<InProgress>,
    /// Where a paused rebase is ("commit 2 of 3"), when one is.
    pub rebase: Option<crate::git::history::RebaseProgress>,
    /// The bisect in progress, if any (N2h).
    pub bisect: Option<crate::git::bisect::Bisect>,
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
    /// Folder views (phase 12b): the josh program found (app copy, then `PATH`), this
    /// repository's views, and the view this tab is, when it is one.
    pub josh: JoshState,
    /// The full ref pinned to the graph's leftmost lane ("Pin to left", D9), from the settings.
    pub pinned_branch: Option<String>,
}

/// What the app knows about folder views (josh) for this repository.
#[derive(Clone, Debug, Default)]
pub struct JoshState {
    /// The josh program; `None` greys out the folder-view items ("Install josh").
    pub program: Option<std::path::PathBuf>,
    /// Views made of this repository.
    pub views: Vec<crate::josh::View>,
    /// This tab shows a view's filtered clone: the view it belongs to.
    pub view: Option<crate::josh::View>,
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
    /// Whether to write the commit-graph cache now: the first page was slow (and there is no
    /// cache), the setting allows it, and it has not been tried for this repository yet.
    pub fn should_speed_up(&self, slow: bool, allowed: bool) -> bool {
        slow && allowed && self.speedup == Speedup::Idle
    }

    /// The worktree other than this one holding `branch`, if any.
    pub fn held_elsewhere(&self, branch: &str) -> Option<&crate::git::worktree::Worktree> {
        crate::git::worktree::held_elsewhere(&self.worktrees, branch, &self.repo.root)
    }
}

/// The full ref of a local or remote branch (the only refs that can be pinned).
pub fn full_branch_ref(r: &Ref) -> Option<String> {
    match r.kind {
        RefKind::Branch => Some(format!("refs/heads/{}", r.name)),
        RefKind::Remote => Some(format!("refs/remotes/{}", r.name)),
        _ => None,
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
            stacks: Vec::new(),
            refs_by_target: Arc::default(),
            remotes: Vec::new(),
            remote_tags: None,
            remote_owners: HashMap::new(),
            commits: Vec::new(),
            rows: Vec::new(),
            layout: Layout::new(),
            more: true,
            total: None,
            loading_page: false,
            refreshing: false,
            suggest_commit_graph: false,
            speedup: Speedup::Idle,
            selection: Selection::WorkingTree,
            error: None,
            github_repo: None,
            forge: crate::forge::RemoteForge::default_plain(),
            remote_forges: Vec::new(),
            commit_message: None,
            sigs: Default::default(),
            commit_files: None,
            listed: 0,
            stashes: Vec::new(),
            in_progress: None,
            rebase: None,
            bisect: None,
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
            josh: JoshState::default(),
            pinned_branch: None,
        }
    }

    /// Replaces the graph from a fresh first page (after a refresh). `listed` is how many commits
    /// git listed for it, before stash bookkeeping commits were hidden.
    pub fn reset_graph(&mut self, commits: Vec<Commit>, listed: usize) {
        self.layout = Layout::pinned(self.pinned_tip());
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
        // Pages are asked for in whole pages (a refresh re-reads every page loaded so far), so
        // a full read is a whole number of them.
        self.more = listed > 0 && listed.is_multiple_of(PAGE);
        self.listed += listed;
        let rows = self.layout.push(
            commits
                .iter()
                .map(|c| (c.id.as_str(), c.parents.as_slice())),
        );
        self.rows.extend(rows);
        self.commits.extend(commits);
    }

    /// Rows in the graph list: the working tree, then every commit of the history. While pages are
    /// still to come the list is sized to the counted total, so dragging the scrollbar's thumb to
    /// the end reaches the real end rather than a bottom that moves as each page arrives.
    pub fn row_count(&self) -> usize {
        let commits = if self.more {
            self.total.unwrap_or(0).max(self.commits.len())
        } else {
            self.commits.len()
        };
        commits + 1
    }

    /// The work-in-progress row is left out of the graph while there is nothing in flight: a
    /// clean working tree and no merge, rebase or other operation under way (maintainer,
    /// 2026-12-18). Shown until the first status read, so it never flickers in on open.
    pub fn wip_hidden(&self) -> bool {
        self.in_progress.is_none()
            && self.status.as_ref().is_some_and(|s| {
                s.files
                    .iter()
                    .all(|f| matches!(f.state, crate::git::status::FileState::Ignored))
            })
    }

    /// The lane colour index of the checked-out commit, once its row is loaded.
    pub fn head_lane_color(&self) -> Option<u8> {
        let head = self.status.as_ref()?.branch.oid.as_deref()?;
        let h = self.commits.iter().position(|c| c.id == head)?;
        Some(self.rows[h].color)
    }

    /// How many list positions come before graph row `ix`: the graph list skips the
    /// work-in-progress row while it is hidden, so list position = row - this.
    pub fn wip_offset(&self) -> usize {
        usize::from(self.wip_hidden())
    }

    /// Row `ix` of the graph list is counted but its commit not read yet: it shows as an empty
    /// placeholder row until its page arrives.
    pub fn is_placeholder(&self, ix: usize) -> bool {
        ix > self.commits.len()
    }

    /// The list is showing rows up to `range_end`: near enough the loaded end (200 rows) that
    /// the next page should be asked for.
    /// How many commits a refresh re-reads: every page loaded so far, so a refresh while
    /// scrolled deep in a long history keeps the rows on screen instead of emptying them and
    /// paging them back in one by one (the screen flickered, maintainer 2026-12-18).
    pub fn refresh_len(&self) -> usize {
        self.listed.div_ceil(PAGE).max(1) * PAGE
    }

    pub fn wants_page(&self, range_end: usize) -> bool {
        range_end + 200 > self.commits.len() + 1
    }

    /// The commit whose first-parent chain keeps lane 0: the pinned branch's, if one is pinned
    /// and still exists, else the checked-out branch's, so the branch you are on sits on the
    /// left (maintainer, 2026-12-18).
    pub fn pinned_tip(&self) -> Option<String> {
        let pinned = self.pinned_branch.as_deref().and_then(|pinned| {
            self.refs
                .iter()
                .find(|r| full_branch_ref(r).as_deref() == Some(pinned))
        });
        pinned
            .or_else(|| {
                self.refs
                    .iter()
                    .find(|r| r.is_head && r.kind == RefKind::Branch)
            })
            .map(|r| r.target.clone())
    }

    /// Lays the loaded commits out again (after the pin changed), keeping the selection.
    pub fn relayout(&mut self) {
        self.layout = Layout::pinned(self.pinned_tip());
        self.rows = self.layout.push(
            self.commits
                .iter()
                .map(|c| (c.id.as_str(), c.parents.as_slice())),
        );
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
    use crate::git::Wait;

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
            format: Default::default(),
            abbrev: 7,
        })
    }

    #[test]
    fn the_list_spans_the_counted_history_until_the_last_page() {
        let mut s = state();
        s.reset_graph(vec![commit("a", &["b"]), commit("b", &[])], PAGE);
        assert_eq!(s.row_count(), 3, "no total yet: the loaded rows");
        s.total = Some(5_000);
        assert_eq!(s.row_count(), 5_001, "sized to the whole history");
        s.append_page(vec![], 0);
        assert_eq!(s.row_count(), 3, "the last page: exactly what was listed");
    }

    #[test]
    fn a_refresh_rereads_every_page_already_loaded() {
        let mut s = state();
        assert_eq!(s.refresh_len(), PAGE, "nothing loaded: one page");
        s.reset_graph(vec![], PAGE);
        s.append_page(vec![], PAGE);
        assert_eq!(s.refresh_len(), 2 * PAGE);
        assert!(s.more, "two whole pages: more may follow");
        s.append_page(vec![], 57);
        assert!(!s.more, "a part page is the end");
        assert_eq!(s.refresh_len(), 3 * PAGE, "rounded up to whole pages");
    }

    /// The graph's long history end to end on a real repository with more than one page:
    /// the counted total sizes the list, rows past the first page are placeholders, and
    /// scrolling to the end asks for and loads the last page (the calls `Tab::refresh` and
    /// `Tab::load_more` make).
    #[test]
    fn a_long_history_is_counted_shown_as_placeholders_and_paged_in() {
        use crate::git::repo::testutil::{init, user_repo};
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("long");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let n = PAGE + 57;
        let mut stream = String::new();
        for i in 1..=n {
            let msg = format!("c{i}");
            stream.push_str(&format!(
                "commit refs/heads/main\nmark :{i}\ncommitter T <t@x> {} +0000\ndata {}\n{msg}\n",
                1_700_000_000 + i,
                msg.len()
            ));
            if i > 1 {
                stream.push_str(&format!("from :{}\n", i - 1));
            }
            stream.push('\n');
        }
        let mut child = std::process::Command::new("git")
            .args(["fast-import", "--quiet"])
            .current_dir(&dir)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stream.as_bytes())
            .unwrap();
        assert!(child.wait().unwrap().success());
        let counted = crate::git::repo::testutil::git(&dir, &["rev-list", "--count", "--all"]);
        let counted: usize = counted.trim().parse().unwrap();
        assert_eq!(counted, n);

        let repo = user_repo(&dir);
        let walk = crate::git::log::Walk::default();
        let mut s = RepoState::new(repo.clone());
        let (commits, listed) = repo.graph_page(&walk, 0, PAGE, &[]).wait().unwrap();
        assert_eq!(listed, PAGE, "a full first page");
        s.reset_graph(commits, listed);
        assert!(s.more);
        s.total = Some(repo.graph_total(&walk, &[]).wait().unwrap());
        assert_eq!(
            s.row_count(),
            counted + 1,
            "the working tree, then every commit"
        );
        assert!(!s.is_placeholder(PAGE), "the last loaded row is real");
        assert!(s.is_placeholder(PAGE + 1), "beyond the page: a placeholder");
        assert!(s.is_placeholder(counted));
        assert!(!s.wants_page(100), "the top of the list asks for nothing");
        // Dragged to the end: the visible range ends at the row count.
        assert!(s.wants_page(s.row_count()));
        let (commits, listed) = repo.graph_page(&walk, s.listed, PAGE, &[]).wait().unwrap();
        assert_eq!(listed, 57);
        s.append_page(commits, listed);
        assert!(!s.more, "the last page");
        assert_eq!(s.row_count(), counted + 1);
        assert!(!s.is_placeholder(counted), "the last row is now read");
        assert_eq!(s.commits.last().unwrap().subject, "c1");
    }

    #[test]
    fn the_commit_graph_is_written_once_and_only_when_allowed() {
        let mut s = state();
        assert!(
            !s.should_speed_up(true, false),
            "the setting off means no run"
        );
        assert!(
            !s.should_speed_up(false, true),
            "a fast first page needs nothing"
        );
        assert!(s.should_speed_up(true, true));
        s.speedup = Speedup::Running;
        assert!(!s.should_speed_up(true, true), "never twice at once");
        s.speedup = Speedup::Failed("no".into());
        assert!(!s.should_speed_up(true, true), "a failure is not retried");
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

    #[test]
    fn a_pinned_branch_keeps_lane_0() {
        use crate::git::refs::{Ref, RefKind};
        let mut s = state();
        // x is the newest tip; main (a's line) is pinned.
        let commits = || vec![commit("x", &["a"]), commit("b", &["a"]), commit("a", &[])];
        s.refs = vec![Ref {
            kind: RefKind::Branch,
            name: "main".into(),
            target: "b".repeat(40),
            is_head: false,
            upstream: None,
            ahead: 0,
            behind: 0,
            gone: false,
        }];
        s.reset_graph(commits(), 3);
        assert_eq!(s.rows[1].column, 1, "unpinned: b is pushed right");
        s.pinned_branch = Some("refs/heads/main".into());
        assert_eq!(s.pinned_tip(), Some("b".repeat(40)));
        s.relayout();
        assert_eq!(
            s.rows.iter().map(|r| r.column).collect::<Vec<_>>(),
            [1, 0, 0]
        );
        s.reset_graph(commits(), 3);
        assert_eq!(s.rows[1].column, 0, "a refresh keeps the pin");
        s.pinned_branch = Some("refs/heads/gone".into());
        assert_eq!(s.pinned_tip(), None);
        // With no pin, the checked-out branch keeps lane 0.
        s.pinned_branch = None;
        s.refs[0].is_head = true;
        assert_eq!(s.pinned_tip(), Some("b".repeat(40)));
    }
}
