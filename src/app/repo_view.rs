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

mod lanes;
pub use lanes::lane_top;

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

/// Whether `from` descends from `to` and is not it, going by the loaded `commits` alone.
fn is_ahead(commits: &[Commit], from: &str, to: &str) -> bool {
    if from == to {
        return false;
    }
    let mut wanted = std::collections::HashSet::from([from]);
    // The graph lists every commit above its parents, so one pass down reaches them all.
    for c in commits {
        if wanted.remove(c.id.as_str()) {
            if c.id == to {
                return true;
            }
            wanted.extend(c.parents.iter().map(String::as_str));
        }
    }
    false
}

/// Why a commit's message cannot be edited now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewordBlock {
    /// Not on the checked-out branch.
    NotOnBranch,
    /// It is a merge, or merges come after it: rewriting would flatten them.
    Merges,
    /// A merge, rebase or the like is under way.
    Paused,
}

/// Whether the message of `id` can be edited on the branch ending at `head`, going by the loaded
/// commits. The newest always can (it is amended), a merge too. Reads no further than `id`.
fn reword_block(commits: &[Commit], head: &str, id: &str) -> Option<RewordBlock> {
    if id == head {
        return None;
    }
    let mut wanted = std::collections::HashSet::from([head]);
    let mut merges = false;
    for c in commits {
        if wanted.remove(c.id.as_str()) {
            merges |= c.parents.len() > 1;
            if c.id == id {
                return merges.then_some(RewordBlock::Merges);
            }
            wanted.extend(c.parents.iter().map(String::as_str));
        } else if c.id == id {
            break;
        }
    }
    Some(RewordBlock::NotOnBranch)
}

/// A file whose changes were just discarded, saved by `git::discarded`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discarded {
    /// The commit holding the file as it was.
    pub id: String,
    pub path: String,
    /// HEAD at the time: once it moves, Undo is about that move first.
    pub head: Option<String>,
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
    /// Shared, so a refresh can merge a fresh page with them off the UI thread while they stay
    /// on screen.
    pub commits: Arc<Vec<Commit>>,
    pub rows: Arc<Vec<Row>>,
    layout: Layout,
    /// The lane pin the rows were laid out with: a refresh keeps rows only when it is unchanged.
    laid_with: Option<String>,
    /// What the loaded history was walked from (`walk_key`): a refresh keeps the rows below
    /// its fresh page only while this is unchanged.
    walked: Option<WalkKey>,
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
    /// The last answer of [`RepoState::reword_block`], with the HEAD and commit it was for.
    reword_kept: std::cell::RefCell<Option<(String, String, Option<RewordBlock>)>>,
    /// Every remote's address, by remote name, as git's config has it.
    pub remote_urls: Vec<(String, String)>,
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
    /// Files discarded since the repository was opened, newest last, for Undo.
    pub discarded: Vec<Discarded>,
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
    /// The status shown is the folder's before a worktree switch, kept on screen (dimmed, not
    /// acted on) until the new folder's status is read, so the right panel never blanks.
    pub status_stale: bool,
}

/// What a switch shown before git answers replaced, to put back if git refuses.
#[derive(Clone, Debug)]
pub struct SwitchBackup {
    branch: crate::git::status::BranchInfo,
    refs: Vec<Ref>,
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
            commits: Arc::default(),
            rows: Arc::default(),
            layout: Layout::new(),
            laid_with: None,
            walked: None,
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
            remote_urls: Vec::new(),
            reword_kept: Default::default(),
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
            discarded: Vec::new(),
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
            status_stale: false,
        }
    }

    /// Replaces the graph from a fresh first page (after a refresh). `listed` is how many commits
    /// git listed for it, before stash bookkeeping commits were hidden.
    pub fn reset_graph(&mut self, commits: Vec<Commit>, listed: usize) {
        self.walked = Some(self.walk_key());
        let stashes = self.stash_ids();
        self.laid_with = self
            .pinned_tip()
            .map(|tip| lane_top(&commits, tip, &stashes));
        self.layout = Layout::pinned(self.laid_with.clone());
        self.commits = Arc::default();
        self.rows = Arc::default();
        self.listed = 0;
        self.more = true;
        if let Selection::Commit(_) = self.selection {
            self.selection = Selection::WorkingTree;
        }
        self.append_page(commits, listed);
    }

    pub fn append_page(&mut self, mut commits: Vec<Commit>, listed: usize) {
        self.more = listed == PAGE;
        self.listed += listed;
        // After a refresh kept the rows below, a page may begin with commits already listed.
        let seen: std::collections::HashSet<&str> = self
            .commits
            .iter()
            .rev()
            .take(64)
            .map(|c| c.id.as_str())
            .collect();
        let repeats = commits
            .iter()
            .take_while(|c| seen.contains(c.id.as_str()))
            .count();
        commits.drain(..repeats);
        let rows = self.layout.push(
            commits
                .iter()
                .map(|c| (c.id.as_str(), c.parents.as_slice())),
        );
        Arc::make_mut(&mut self.rows).extend(rows);
        Arc::make_mut(&mut self.commits).extend(commits);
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
    /// What a refresh merges its fresh page into: cheap to take (shared lists), and the pin
    /// the new refs give.
    pub fn graph_snapshot(&self, pinned_tip: Option<String>) -> GraphSnapshot {
        GraphSnapshot {
            commits: self.commits.clone(),
            rows: self.rows.clone(),
            layout: self.layout.clone(),
            laid_with: self.laid_with.clone(),
            pinned_tip,
            stashes: self.stash_ids(),
            more: self.more,
            walked: self.walked.clone(),
            walk_now: self.walk_key(),
        }
    }

    /// The walk's settings and the names of the refs it starts from. Hiding a branch, deleting
    /// one or changing a filter can drop commits deep in the history, below any refresh page.
    pub fn walk_key(&self) -> WalkKey {
        let mut names: Vec<String> = self.refs.iter().map(|r| r.name.clone()).collect();
        names.sort_unstable();
        (self.walk.clone(), names)
    }

    /// Puts a merged graph in place (on the UI thread: only swaps). A selected commit is
    /// dropped, as the caller selects it again by id.
    pub fn take_graph(&mut self, g: Graph) {
        self.commits = g.commits;
        self.rows = g.rows;
        self.layout = g.layout;
        self.laid_with = g.laid_with;
        self.walked = g.walked;
        self.listed = g.listed;
        self.more = g.more;
        if let Selection::Commit(_) = self.selection {
            self.selection = Selection::WorkingTree;
        }
    }

    /// `merge_page` and `take_graph` in one step, for tests.
    #[cfg(test)]
    pub fn refresh_graph(&mut self, commits: Vec<Commit>, listed: usize) {
        let snap = self.graph_snapshot(self.pinned_tip());
        self.take_graph(merge_page(&snap, commits, listed));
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

    /// The commits the stashes are kept in.
    pub fn stash_ids(&self) -> Vec<String> {
        self.stashes.iter().map(|s| s.id.clone()).collect()
    }

    /// Lays the loaded commits out again (after the pin changed), keeping the selection. The
    /// work is `lay_out`, run off the UI thread by the caller.
    pub fn take_layout(&mut self, pin: Option<String>, (layout, rows): (Layout, Vec<Row>)) {
        self.laid_with = pin;
        self.layout = layout;
        self.rows = Arc::new(rows);
    }

    /// Sets the refs and stashes; the stashes become refs too, so the graph labels them.
    pub fn set_refs(&mut self, mut refs: Vec<Ref>, stashes: Vec<Stash>) {
        refs.extend(stashes.iter().map(crate::git::refs::stash_ref));
        self.refs_by_target = Arc::new(crate::git::refs::by_target(&refs));
        self.refs = refs;
        self.stashes = stashes;
    }

    /// Shows a switch to local branch `name` at once, before git runs: the branch's label
    /// becomes the checked-out one and the work-in-progress row moves to its tip. Returns what
    /// was replaced, for [`RepoState::undo_switch`] when git refuses; `None` (nothing changed)
    /// when the branch or the status is not known.
    pub fn show_switch(&mut self, name: &str) -> Option<SwitchBackup> {
        let target = self
            .refs
            .iter()
            .find(|r| r.kind == RefKind::Branch && r.name == name)?
            .clone();
        let status = self.status.as_mut()?;
        let backup = SwitchBackup {
            branch: status.branch.clone(),
            refs: self.refs.clone(),
        };
        status.branch.head = Some(target.name.clone());
        status.branch.oid = Some(target.target.clone());
        status.branch.upstream = target.upstream.clone();
        status.branch.ahead = target.ahead;
        status.branch.behind = target.behind;
        let mut refs: Vec<Ref> = self
            .refs
            .iter()
            .filter(|r| r.kind != RefKind::Stash)
            .cloned()
            .collect();
        for r in &mut refs {
            if r.kind == RefKind::Branch {
                r.is_head = r.name == name;
            }
        }
        let stashes = std::mem::take(&mut self.stashes);
        self.set_refs(refs, stashes);
        Some(backup)
    }

    /// Puts back what [`RepoState::show_switch`] replaced (git refused the switch).
    pub fn undo_switch(&mut self, backup: SwitchBackup) {
        if let Some(status) = self.status.as_mut() {
            status.branch = backup.branch;
        }
        self.refs_by_target = Arc::new(crate::git::refs::by_target(&backup.refs));
        self.refs = backup.refs;
    }

    /// The redo that applies now: the newest, while HEAD is still where its undo left it.
    pub fn current_redo(&self) -> Option<&Redo> {
        let head = self.status.as_ref()?.branch.oid.as_deref()?;
        self.redo.last().filter(|r| r.after == head)
    }

    /// The discard Undo would put back now: the newest, while HEAD is where it was then.
    pub fn last_discarded(&self) -> Option<&Discarded> {
        let head = &self.status.as_ref()?.branch.oid;
        self.discarded.last().filter(|d| d.head == *head)
    }

    pub fn take_discarded(&mut self) -> Option<Discarded> {
        self.last_discarded()?;
        self.discarded.pop()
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

    /// The ref the checked-out branch can catch up to when `r` is right-clicked: `r` itself when
    /// it is ahead of the current branch, or, on the current branch, its copy on the remote
    /// (maintainer, 2026-12-22). `None` when there is nothing to gain, the two have parted, or
    /// the loaded history does not say.
    pub fn catch_up_target(&self, r: &Ref) -> Option<&Ref> {
        let head = self
            .refs
            .iter()
            .find(|x| x.kind == RefKind::Branch && x.is_head)?;
        let to = if r.kind == RefKind::Branch && r.name == head.name {
            let copy = match &head.upstream {
                Some(up) => up.clone(),
                None => format!("{}/{}", self.default_remote()?, head.name),
            };
            self.refs
                .iter()
                .find(|x| x.kind == RefKind::Remote && x.name == copy)?
        } else {
            self.refs
                .iter()
                .find(|x| x.kind == r.kind && x.name == r.name)?
        };
        (matches!(to.kind, RefKind::Branch | RefKind::Remote)
            && is_ahead(&self.commits, &to.target, &head.target))
        .then_some(to)
    }

    /// HEAD's commit, on a branch or not.
    pub fn head_id(&self) -> Option<&str> {
        self.status.as_ref()?.branch.oid.as_deref()
    }

    /// Why commit `id`'s message cannot be edited now, if it cannot. Asked on every frame, so the
    /// answer is kept until HEAD or the commit asked about changes.
    pub fn reword_block(&self, id: &str) -> Option<RewordBlock> {
        if self.in_progress.is_some() {
            return Some(RewordBlock::Paused);
        }
        let Some(head) = self.head_id() else {
            return Some(RewordBlock::NotOnBranch);
        };
        let mut kept = self.reword_kept.borrow_mut();
        match &*kept {
            Some((h, i, block)) if h == head && i == id => *block,
            _ => {
                let block = reword_block(&self.commits, head, id);
                *kept = Some((head.to_string(), id.to_string(), block));
                block
            }
        }
    }

    /// What local branch `r`, which is not checked out, can catch up to: its copy on the remote,
    /// and the checked-out branch, each when it is straight ahead of `r`. On one commit, the
    /// checked-out branch alone.
    pub fn ahead_of_other(&self, r: &Ref) -> Vec<&Ref> {
        if r.kind != RefKind::Branch || r.is_head {
            return Vec::new();
        }
        let head = self
            .refs
            .iter()
            .find(|x| x.kind == RefKind::Branch && x.is_head)
            .filter(|h| is_ahead(&self.commits, &h.target, &r.target));
        let copy = match &r.upstream {
            Some(up) => Some(up.clone()),
            None => self.default_remote().map(|d| format!("{d}/{}", r.name)),
        };
        let copy = self
            .refs
            .iter()
            .find(|x| x.kind == RefKind::Remote && Some(&x.name) == copy.as_ref())
            .filter(|c| head.is_none_or(|h| h.target != c.target))
            // Git counted against the followed branch, however far down the history it is.
            .filter(|c| match r.upstream {
                Some(_) => r.behind > 0 && r.ahead == 0,
                None => is_ahead(&self.commits, &c.target, &r.target),
            });
        copy.into_iter().chain(head).collect()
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

/// The loaded graph as a refresh found it (`RepoState::graph_snapshot`).
pub struct GraphSnapshot {
    pub commits: Arc<Vec<Commit>>,
    pub rows: Arc<Vec<Row>>,
    pub layout: Layout,
    pub laid_with: Option<String>,
    pub pinned_tip: Option<String>,
    /// The stashes' commits, which never carry a branch's lane up (`lane_top`).
    pub stashes: Vec<String>,
    pub more: bool,
    /// What the loaded rows were walked from, and what the fresh page was.
    pub walked: Option<WalkKey>,
    pub walk_now: WalkKey,
}

/// The walk's settings and its starting refs' names, sorted (`RepoState::walk_key`).
pub type WalkKey = (crate::git::log::Walk, Vec<String>);

/// A graph ready to put in place (`RepoState::take_graph`).
pub struct Graph {
    pub commits: Arc<Vec<Commit>>,
    pub rows: Arc<Vec<Row>>,
    pub layout: Layout,
    pub laid_with: Option<String>,
    pub walked: Option<WalkKey>,
    pub listed: usize,
    pub more: bool,
}

/// Lays out `commits` from the top with the lane pin: pure, and slow on a long history, so
/// it runs off the UI thread.
pub fn lay_out(commits: &[Commit], pinned_tip: Option<String>) -> (Layout, Vec<Row>) {
    let mut layout = Layout::pinned(pinned_tip);
    let rows = layout.push(
        commits
            .iter()
            .map(|c| (c.id.as_str(), c.parents.as_slice())),
    );
    (layout, rows)
}

/// Merges a refresh's fresh first page into the loaded graph (pure; run off the UI thread).
/// A refresh reads one page whatever has been loaded; when the page's last commit is one
/// already loaded, the history below it is unchanged, so the rows below are kept and only the
/// top is replaced. Scrolled deep in a long history the rows on screen stay (they emptied and
/// paged back in one by one: the screen flickered, maintainer 2026-12-18), and a refresh costs
/// one page however much is loaded. A rewritten history (rebase, forced pull) matches nothing
/// and starts again from the page.
pub fn merge_page(snap: &GraphSnapshot, page: Vec<Commit>, listed: usize) -> Graph {
    let pin = snap
        .pinned_tip
        .clone()
        .map(|tip| lane_top(&page, tip, &snap.stashes));
    let fresh = |page: Vec<Commit>| {
        let (layout, rows) = lay_out(&page, pin.clone());
        Graph {
            commits: Arc::new(page),
            rows: Arc::new(rows),
            layout,
            laid_with: pin.clone(),
            walked: Some(snap.walk_now.clone()),
            listed,
            more: listed == PAGE,
        }
    };
    // A changed walk may have dropped commits below the page: start again from it.
    if snap.walked.as_ref() != Some(&snap.walk_now) {
        return fresh(page);
    }
    let found = (listed == PAGE)
        .then(|| meeting_point(&snap.commits, &page))
        .flatten();
    let Some(k) = found else {
        return fresh(page);
    };
    let tail = &snap.commits[k + 1..];
    // Git's count to the end of the kept rows: a stash's hidden commits deep in the kept run
    // are left out, so the next page may start a little early; `append_page` drops repeats.
    let listed = listed + tail.len();
    // The old run's lane state where the two meet, laid out again from the old top only.
    let (before, _) = lay_out(&snap.commits[..=k], snap.laid_with.clone());
    let (after, top_rows) = lay_out(&page, pin.clone());
    let mut commits = page;
    commits.extend_from_slice(tail);
    let (layout, rows) = if before == after {
        // The lanes meet the kept rows exactly as before: they stand as drawn, and the layout
        // carries on from where it was.
        let mut rows = top_rows;
        rows.extend_from_slice(&snap.rows[k + 1..]);
        (snap.layout.clone(), rows)
    } else {
        // A line now passes the meeting point (a new branch forked below it): lay out all.
        lay_out(&commits, pin.clone())
    };
    Graph {
        commits: Arc::new(commits),
        rows: Arc::new(rows),
        layout,
        laid_with: pin.clone(),
        walked: Some(snap.walk_now.clone()),
        listed,
        more: snap.more,
    }
}

/// Where a fresh first page meets the loaded history: the index, in the loaded commits, of
/// the page's last commit, when more than the page is loaded and it is among them.
fn meeting_point(loaded: &[Commit], page: &[Commit]) -> Option<usize> {
    let last = page.last()?;
    if loaded.len() <= page.len() {
        return None;
    }
    // History moves by a few commits between refreshes: look a few pages down, no further.
    loaded
        .iter()
        .take(4 * PAGE)
        .position(|c| c.id == last.id)
        .filter(|&k| k + 1 < loaded.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::CommandLog;
    use crate::git::Wait;

    pub(super) fn commit(id: &str, parents: &[&str]) -> Commit {
        Commit {
            id: id.repeat(40),
            parents: parents.iter().map(|p| p.repeat(40)).collect(),
            author_name: "A".into(),
            author_email: "a@x".into(),
            author_time: 0,
            subject: id.into(),
        }
    }

    pub(super) fn state() -> RepoState {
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
    fn a_branch_catches_up_only_straight_ahead() {
        let mut s = state();
        // d (develop) merges b, which sits on a (main); x (side) parted at the root.
        s.reset_graph(
            vec![
                commit("d", &["a", "b"]),
                commit("b", &["a"]),
                commit("x", &["r"]),
                commit("a", &["r"]),
                commit("r", &[]),
            ],
            PAGE,
        );
        s.remotes = vec!["origin".into()];
        let r = |kind, name: &str, at: &str| Ref {
            kind,
            name: name.into(),
            target: at.repeat(40),
            is_head: name == "main",
            upstream: None,
            ahead: 0,
            behind: 0,
            gone: false,
        };
        let remote = || RefKind::Remote;
        s.refs = vec![
            r(RefKind::Branch, "main", "a"),
            r(RefKind::Branch, "develop", "d"),
            r(RefKind::Branch, "side", "x"),
            r(RefKind::Branch, "old", "r"),
            r(remote(), "origin/main", "b"),
            r(RefKind::Tag, "v1", "d"),
        ];
        let to = |i: usize| s.catch_up_target(&s.refs[i]).map(|t| t.name.as_str());
        assert_eq!(to(1), Some("develop"), "through a merge's parents");
        assert_eq!(to(2), None, "parted");
        assert_eq!(to(3), None, "behind the current branch");
        assert_eq!(to(4), Some("origin/main"));
        assert_eq!(to(0), Some("origin/main"), "itself, tracked or not");
        assert_eq!(to(5), None, "a tag is not a branch");
        s.refs[4].target = "a".repeat(40);
        assert_eq!(s.catch_up_target(&s.refs[0]), None, "up to date");

        // The others, while `main` is checked out.
        let to = |s: &RepoState, i: usize| -> Vec<String> {
            let ahead = s.ahead_of_other(&s.refs[i]);
            ahead.iter().map(|t| t.name.clone()).collect()
        };
        assert_eq!(to(&s, 3), ["main"], "behind the current branch");
        assert!(to(&s, 0).is_empty(), "the current branch itself");
        assert!(to(&s, 1).is_empty(), "ahead of it");
        assert!(to(&s, 2).is_empty(), "parted");
        s.refs.push(r(remote(), "origin/old", "b"));
        assert_eq!(
            to(&s, 3),
            ["origin/old", "main"],
            "its copy on the remote too"
        );
        s.refs[6].target = "a".repeat(40);
        assert_eq!(to(&s, 3), ["main"], "one item when both are one commit");
        // A followed branch goes by git's own count, loaded or not.
        s.refs[6].target = "f".repeat(40);
        s.refs[3].upstream = Some("origin/old".into());
        (s.refs[3].behind, s.refs[3].ahead) = (400, 0);
        assert_eq!(to(&s, 3), ["origin/old", "main"]);
        s.refs[3].ahead = 1;
        assert_eq!(to(&s, 3), ["main"]);
    }

    #[test]
    fn a_message_can_be_edited_on_the_branch_and_above_its_merges() {
        // d, c on main; m merges x into a; y is somebody else's.
        let list = [
            commit("y", &["r"]),
            commit("d", &["c"]),
            commit("c", &["m"]),
            commit("m", &["a", "x"]),
            commit("x", &["r"]),
            commit("a", &["r"]),
            commit("r", &[]),
        ];
        let id = |c: &str| c.repeat(40);
        let ask = |head: &str, c: &str| reword_block(&list, &id(head), &id(c));
        assert_eq!(ask("d", "d"), None);
        assert_eq!(ask("d", "c"), None);
        assert_eq!(ask("m", "m"), None, "the newest is amended, merge or not");
        assert_eq!(ask("d", "m"), Some(RewordBlock::Merges));
        assert_eq!(ask("d", "a"), Some(RewordBlock::Merges));
        assert_eq!(ask("d", "y"), Some(RewordBlock::NotOnBranch));
        assert_eq!(ask("c", "d"), Some(RewordBlock::NotOnBranch));
    }

    /// A line of `n` commits, newest first, each the parent of the one before.
    fn line(from: usize, n: usize) -> Vec<Commit> {
        (from..from + n)
            .map(|i| commit(&format!("c{i}"), &[format!("c{}", i + 1).as_str()]))
            .collect()
    }

    #[test]
    fn a_refresh_keeps_the_rows_below_its_page() {
        let mut s = state();
        s.reset_graph(line(0, PAGE), PAGE);
        s.append_page(line(PAGE, PAGE), PAGE);
        let deep = s.rows[1_500].clone();
        // Two new commits on top: the page now ends two commits higher.
        let mut page = line(0, PAGE - 2);
        page.insert(0, commit("n1", &["n2"]));
        page.insert(1, commit("n2", &["c0"]));
        s.refresh_graph(page, PAGE);
        assert_eq!(s.commits.len(), 2 * PAGE + 2, "the second page is kept");
        assert_eq!(s.commits[0].subject, "n1");
        assert_eq!(s.commits[1_502].subject, "c1500");
        assert_eq!(s.rows[1_502], deep, "kept rows stand as drawn");
        assert!(s.more);
        assert_eq!(
            s.listed,
            2 * PAGE + 2,
            "the next page starts after the kept rows"
        );
    }

    /// Hiding a branch can drop commits deep below the page while the page itself is the same:
    /// the kept rows would bring them back, so a changed walk starts again from the page.
    #[test]
    fn a_changed_walk_starts_again_from_the_page() {
        let mut s = state();
        s.reset_graph(line(0, PAGE), PAGE);
        s.append_page(line(PAGE, PAGE), PAGE);
        s.walk.hide = vec!["refs/heads/old".into()];
        let mut page = line(0, PAGE - 2);
        page.insert(0, commit("n1", &["n2"]));
        page.insert(1, commit("n2", &["c0"]));
        s.refresh_graph(page.clone(), PAGE);
        assert_eq!(s.commits.len(), PAGE, "the old tail is dropped");
        // The same walk again keeps the tail once more is loaded.
        s.append_page(line(PAGE - 2, PAGE), PAGE);
        s.refresh_graph(page, PAGE);
        assert!(
            s.commits.len() > PAGE,
            "an unchanged walk keeps the rows below"
        );
    }

    #[test]
    fn a_rewritten_history_starts_again_from_the_page() {
        let mut s = state();
        s.reset_graph(line(0, PAGE), PAGE);
        s.append_page(line(PAGE, PAGE), PAGE);
        s.refresh_graph(line(10_000, PAGE), PAGE);
        assert_eq!(s.commits.len(), PAGE, "nothing matched: only the page");
        assert_eq!(s.listed, PAGE);
    }

    #[test]
    fn a_page_repeating_the_kept_rows_drops_the_repeats() {
        let mut s = state();
        s.reset_graph(line(0, PAGE), PAGE);
        s.append_page(line(PAGE - 3, 10), 10);
        assert_eq!(s.commits.len(), PAGE + 7);
        assert_eq!(s.commits[PAGE].subject, format!("c{PAGE}"));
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
            .env(crate::git::runner::CEILING, crate::git::runner::ceiling())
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
        let tip = s.pinned_tip();
        s.take_layout(tip.clone(), lay_out(&s.commits, tip));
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

    pub(super) fn branch(name: &str, target: &str, head: bool) -> Ref {
        Ref {
            kind: RefKind::Branch,
            name: name.into(),
            target: target.into(),
            is_head: head,
            upstream: None,
            ahead: 0,
            behind: 0,
            gone: false,
        }
    }

    #[test]
    fn a_switch_shows_at_once_and_is_put_back_when_git_refuses() {
        let mut s = state();
        s.status = Some(Status {
            branch: crate::git::status::BranchInfo {
                oid: Some("a1".into()),
                head: Some("main".into()),
                ..Default::default()
            },
            ..Default::default()
        });
        s.set_refs(
            vec![branch("main", "a1", true), branch("topic", "b2", false)],
            Vec::new(),
        );
        let backup = s.show_switch("topic").expect("known branch");
        let st = s.status.as_ref().expect("status kept, never blanked");
        assert_eq!(st.branch.head.as_deref(), Some("topic"));
        assert_eq!(st.branch.oid.as_deref(), Some("b2"));
        assert!(s.refs.iter().any(|r| r.name == "topic" && r.is_head));
        assert!(s.refs.iter().any(|r| r.name == "main" && !r.is_head));
        assert!(s.refs_by_target["b2"][0].is_head);
        s.undo_switch(backup);
        let st = s.status.as_ref().expect("status kept");
        assert_eq!(st.branch.head.as_deref(), Some("main"));
        assert!(s.refs_by_target["a1"][0].is_head);
        assert!(s.show_switch("nowhere").is_none());
    }
}
