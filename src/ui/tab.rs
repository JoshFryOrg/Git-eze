//! The main window: welcome screen, or one repository with sidebar, graph, detail pane and command log.

use crate::ui::size::Radius as _;
use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::component::ActiveTheme;
use gpui_kit::component::button::Button;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::word_diff::Unit;
use crate::ui::zoom::px;
use crate::ui::{button::IconSegment, icons};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};

mod accounts;
mod ai;
mod ai_assist;
mod bisect;
mod branches;
mod clone;
mod conflicts;
mod diff_view;
mod drop;
mod editor;
mod explore;
mod file_preview;
mod folders;
mod github;
mod history;
mod large;
mod notices;
mod preview;
mod publish;
mod review;
mod signin;
mod signin_dialog;
mod signing;
mod stacks;
mod staging;
mod timeline;
mod tools;
#[cfg(test)]
mod ui_tests;
mod updates;
mod welcome;
mod why;
mod worktrees;

use staging::{CommitBox, ListKind};

use super::app_state;
use super::autoscroll::{self, AutoScroll};
use super::graph_view::{self, graph_cell};
use super::keymap::*;
use super::labels::{RemotePics, clip, label_chip_plain};
use super::layout;
use super::status;
use super::strings as s;
use crate::app::file_tree::{self, TreeRow};
use crate::app::ref_labels::{self, Label};
use crate::app::repo_view::{PAGE, RepoState, Selection, Speedup};
use crate::app::settings::GraphColumn;
use crate::app::settings::Settings;
use crate::app::time;
use crate::avatar::{self, Avatar, Avatars, Lookup};
use crate::git::diff::{ChangedFile, PatchSource};
use crate::git::refs::RefKind;
use crate::git::repo::{Repo, check_git};
use crate::git::status::{FileEntry, FileState};
use crate::git::{CommandLog, GitError};
use gpui_kit::assets::IconName;
use std::collections::HashMap;

/// A right-click menu's builder, boxed so a row can pick one of several.
type MenuBuilder = Box<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

pub const ROW_HEIGHT: f32 = 26.;

/// A list row's height: `ROW_HEIGHT` at the default 16 px font, and taller as the theme's font
/// grows (a bigger UI font, zoom), so taller fonts never clip. Every fixed-height row uses this.
pub fn row_height(theme: &gpui_kit::component::Theme) -> f32 {
    // The theme font size is already zoomed; rows are sized in unzoomed pixels.
    ROW_HEIGHT.max(crate::ui::zoom::unzoom(theme.font_size) * 1.625)
}

/// Above this, the first graph page is slow enough to suggest a commit-graph file (measured
/// 2026-12-14 on a 100k-commit repo: about 0.65 s per page without one, 0.13 s with).
const SLOW_FIRST_PAGE: Duration = Duration::from_millis(400);
/// How strongly the selected graph row is tinted with its lane's full colour.
const SELECTED_TINT: f32 = 0.40;
/// How strongly the checked-out commit's row is tinted with its lane's colour: between the
/// others' faint tint and the selection (the maintainer's reference, 2026-12-18).
const HEAD_TINT: f32 = 0.22;
/// Every graph row's tint: its lane's colour, dimmed and mostly greyed (maintainer, 2026-12-18:
/// the full-colour bands were too bright).
const LANE_TINT: f32 = 0.10;
/// How much of the lane colour's saturation the unselected tint keeps.
const LANE_TINT_SATURATION: f32 = 0.55;

/// A graph row's tint, inset from the row's top and bottom so a thin line of the background
/// shows between rows (the maintainer's reference, 2026-12-18). Added before the row's content,
/// so it paints underneath it.
fn row_band(color: Hsla) -> Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .top(px(crate::ui::layout::ROW_GAP))
        .bottom(px(crate::ui::layout::ROW_GAP))
        .bg(color)
}

/// The faint, greyed tint behind an unselected graph row.
fn lane_tint(lane: Hsla) -> Hsla {
    Hsla {
        s: lane.s * LANE_TINT_SATURATION,
        ..lane
    }
    .opacity(LANE_TINT)
}

mod rebase;
mod repo_sets;
mod settings;

pub fn bind_keys(cx: &mut App) {
    rebase::bind_rebase_keys(cx);
    tools::bind_tool_keys(cx);
    super::keymap::bind(cx);
    // After the window-wide keys, so the editor's own undo, redo and find outrank them.
    editor::bind_editor_keys(cx);
}

/// What a tab tells the window holding it.
pub enum TabEvent {
    /// A repository was opened or closed here: the tab's title and the session change.
    Changed,
    /// The repository asked for is already open in another tab or window, which got the focus.
    Duplicate,
}

impl EventEmitter<TabEvent> for Tab {}

pub struct Tab {
    /// This view's id, for the shared repository list.
    id: EntityId,
    focus: FocusHandle,
    settings: Settings,
    log: CommandLog,
    git_version: Result<String, String>,
    repo: Option<RepoState>,
    open_error: Option<String>,
    show_log: bool,
    /// The undo timeline panel is open, and what it last read.
    show_timeline: bool,
    timeline: Option<Result<Vec<crate::git::timeline::Moment>, String>>,
    graph_scroll: UniformListScrollHandle,
    autoscroll: Option<AutoScroll>,
    _autoscroll_task: Option<Task<()>>,
    avatars: Avatars,
    /// The diff shown in place of the graph, and where it came from.
    /// The open diff's rows as drawn, and the patch they came from (for copying and labels).
    diff_rows: Option<std::rc::Rc<crate::app::diff_rows::DiffRows>>,
    diff_shown: Option<std::rc::Rc<crate::git::patch::FilePatch>>,
    /// Old and new side by side rather than one column.
    diff_split: bool,
    /// How finely changed lines are compared (`None`: whole lines only).
    diff_words: Option<crate::app::word_diff::Unit>,
    diff_scroll: UniformListScrollHandle,
    /// A line selection is being dragged.
    diff_drag: bool,
    diff_open: Option<PatchSource>,
    diff_error: Option<String>,
    /// A patch is being read for the open diff: shows "Loading" rather than "No changes".
    diff_loading: bool,
    /// The patch read in flight; replacing it drops the old one, which stops its `git diff`.
    _diff_task: Option<Task<()>>,
    /// The selected commit's file and message read in flight, replaced the same way.
    _commit_task: Option<Task<()>>,
    /// File lists show folders (true) or full paths (false).
    tree_view: bool,
    /// A panel or column edge being dragged, and the layout as dragged so far (saved on drop).
    splitter: Option<layout::Splitter>,
    live_layout: Option<crate::app::settings::LayoutPrefs>,
    /// Panel widths fitted to the window at the last render.
    panels: layout::Panels,
    /// The left panel shown in full although the window is narrow enough to fold it.
    sidebar_peek: bool,
    /// The window is narrow enough that toolbar buttons show their icon only.
    compact: bool,
    /// Narrower still: the less used toolbar buttons move into a "More" menu.
    narrow: bool,
    /// The graph columns that fit at the last render, and the graph column's width.
    graph_cols: Vec<GraphColumn>,
    graph_width: f32,
    /// The graph column is narrower than its lanes: one column of dots, no lines.
    graph_mode: layout::GraphMode,
    /// The graph table's sideways scroll, for its scrollbar and its edge shades.
    graph_h: ScrollHandle,
    /// The toolbar's sideways scroll (at high zoom it is wider than the window).
    toolbar_h: ScrollHandle,
    /// The diff header's buttons scroll sideways when the pane is narrow.
    diff_head_h: ScrollHandle,
    /// Scroll of the file preview above the diff (pictures, archive lists).
    diff_extra_scroll: ScrollHandle,
    /// The open repository is a linked worktree, not a main checkout (the tab shows an icon).
    linked_worktree: bool,
    /// The user picked the work-in-progress row; otherwise a refresh shows the checked-out
    /// commit in the right panel (maintainer, 2026-12-18: WIP's panel only when clicked).
    wip_chosen: bool,
    /// Folders in a file tree the user opened (true) or closed (false), by list and path; any
    /// other folder starts closed.
    open_folders: HashMap<(&'static str, String), bool>,
    /// The commit's file panel lists every file at the commit, not only the changed ones.
    all_files: bool,
    /// Every file at the commit shown, once read (`git ls-tree`).
    all_files_list: Option<(String, Result<Vec<String>, String>)>,
    /// The open diff's patch, parsed for hunk and line staging (working-tree diffs).
    diff_patch: Option<crate::git::patch::FilePatch>,
    commit_box: CommitBox,
    /// A write is running.
    busy: bool,
    /// The last write's error, shown above the commit box.
    op_error: Option<String>,
    /// `claude` was found for "Write with AI" (looked up once per tab).
    ai_found: std::cell::Cell<Option<bool>>,
    /// Settings' AI status line (`claude auth status`), read when Settings opens.
    ai_status: Option<String>,
    /// Claude's commit message while it streams and until it is used or discarded.
    ai_draft: Option<ai::AiDraft>,
    /// A refresh was asked for while one was running.
    refresh_pending: bool,
    /// The file row under the pointer: (list id, row key).
    hovered_row: Option<(&'static str, usize)>,
    /// The diff's line selection, kept here because any click (a hunk-bar button included)
    /// clears the diff's own copy.
    line_selection: Option<(diff_view::LineAt, diff_view::LineAt)>,
    /// The graph row whose ref labels are expanded (the pointer is over them).
    hovered_refs: Option<usize>,
    /// The pointer left the expanded labels while a right-click menu opened from one was up:
    /// they stay until the menu closes, or the menu (its trigger) would vanish with them.
    refs_held: bool,
    /// The long command running now (fetch, pull, push, clone) and its progress.
    progress: Option<(&'static str, crate::git::runner::Progress)>,
    /// What the last long command finished ("Pushed"), shown until the refresh after it has
    /// redrawn the graph and a moment more, so the moved branch is seen with the notice.
    progress_done: Option<&'static str>,
    /// A saved view's search, applied on the next frame (`Some(None)` closes the search).
    view_search: Option<Option<crate::git::search::Query>>,
    _progress_task: Option<Task<()>>,
    /// The background fetch timer (none when the interval setting is 0).
    _fetch_task: Option<Task<()>>,
    /// A short success message (a patch saved), shown until dismissed or the next write.
    op_notice: Option<String>,
    /// The first commit picked to start a bisect, and what it was marked (N2h).
    bisect_first: Option<(String, crate::git::bisect::Mark)>,
    /// A commit or push stopped by a hook, with Retry.
    hook_failure: Option<history::HookFailure>,
    /// The interactive rebase editor, shown in place of the graph while open.
    rebase: Option<rebase::RebaseEditor>,
    /// Commits marked with Ctrl+click or Shift+click in the graph (for cherry-pick and squash of
    /// several).
    marked: Vec<String>,
    /// The conflict editor, shown in place of the graph while open.
    conflict: Option<conflicts::ConflictEditor>,
    /// Which pull requests the left panel lists (per window).
    pr_filter: crate::app::github_state::PrFilter,
    /// Left panel sections closed in this repository (remembered in its settings).
    collapsed: std::collections::HashSet<String>,
    /// Name folders closed in the left panel (`section:path`), for this session only.
    closed_folders: std::collections::HashSet<String>,
    /// The left panel's virtual list and the items it was last given.
    side_list: ListState,
    side_rows: std::rc::Rc<Vec<branches::SideItem>>,
    /// The graph row whose right-click menu is open, drawn marked meanwhile.
    menu_row: Option<usize>,
    /// The pull request shown in place of the graph, per window.
    pr_view: Option<github::PrView>,
    /// The timer that reads GitHub again while the window is focused.
    _gh_task: Option<Task<()>>,
    /// The commit search over the graph (Ctrl+F), per window.
    search: Option<explore::SearchBar>,
    /// File history, blame or a comparison, shown in place of the graph.
    explore: Option<explore::Explore>,
    /// A commit to select once the graph has loaded far enough, and whether to say so when it
    /// is not there.
    pending_jump: Option<(String, bool)>,
    /// The repository settings page (LFS storage, locks), shown in place of the graph.
    repo_page: Option<worktrees::RepoPage>,
    /// The submodule summary or LFS view for the open diff.
    diff_extra: Option<worktrees::DiffExtra>,
    /// Commits selected here, for back and forward.
    nav: crate::app::nav::History<String>,
    /// A back or forward step is moving the selection: do not record it as a new visit.
    navigating: bool,
    /// The command palette or repository switcher, when open.
    palette: Option<tools::Palette>,
    /// The shortcut sheet is open.
    sheet: bool,
    /// The app settings page, shown in place of the graph.
    settings_page: Option<settings::SettingsPage>,
    accounts_info: signin::AccountsInfo,
    /// The "Sign in to GitHub" dialog's state while it is open.
    signin_flow: Option<signin_dialog::SignInFlow>,
    publish_flow: Option<publish::PublishFlow>,
    /// The Updates page, shown in place of the graph.
    updates_page: Option<updates::UpdatesPage>,
    /// The first-launch welcome, drawn over the tab while open (phase 18c).
    welcome: Option<welcome::Welcome>,
    /// Focus for the graph, the file lists and the diff, for keyboard navigation.
    graph_focus: FocusHandle,
    files_focus: FocusHandle,
    diff_focus: FocusHandle,
    sheet_focus: FocusHandle,
    /// The shortcut sheet's search box, while the sheet is open.
    sheet_query: Option<Entity<gpui_kit::component::input::InputState>>,
    /// Find in the open diff.
    diff_find: Option<tools::DiffFind>,
    /// The open diff shows the whole file rather than the changes with a little context.
    whole_file: bool,
    /// Show text that reads better rendered (Markdown, CSV, JSON) rendered instead of its diff.
    diff_rendered: bool,
    /// The rendered file for the open diff: its source, and the result once read.
    diff_render: Option<(
        PatchSource,
        Option<crate::app::file_preview::text::Rendered>,
    )>,
    /// A working-tree file being edited, shown in place of the diff (N2l).
    editor: Option<editor::FileEditor>,
    /// What waits on the editor's Save / Discard / Cancel prompt, and whether it closes the editor.
    editor_leave: Option<(bool, editor::Leave)>,
    /// The file the editor last showed, for Back to the diff.
    last_edited: Option<String>,
    /// The window this tab last drew in, to ask about unsaved edits from where no window is at hand.
    window_handle: Option<AnyWindowHandle>,
    _subs: Vec<Subscription>,
}

impl Tab {
    pub fn new(initial: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = app_state::settings(cx).clone();
        let log = CommandLog::default();
        // Whether git runs is checked without holding the UI thread; the window shows the
        // problem once the answer is in.
        let git_version = Ok(String::new());
        let (git, check_log) = (settings.git(), log.clone());
        cx.spawn(async move |this, cx| {
            let v = check_git(&git, &check_log).await.map_err(|e| e.to_string());
            let _ = this.update(cx, |this, cx| {
                this.git_version = v;
                cx.notify();
            });
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let commit_box = Self::new_commit_box(window, cx);
        let diff_split = settings.diff_split;
        let mut this = Self {
            id: cx.entity_id(),
            focus,
            settings,
            log,
            git_version,
            repo: None,
            open_error: None,
            show_log: false,
            show_timeline: false,
            timeline: None,
            graph_scroll: UniformListScrollHandle::new(),
            autoscroll: None,
            _autoscroll_task: None,
            avatars: Avatars::default(),
            diff_rows: None,
            diff_shown: None,
            diff_split,
            diff_words: Some(crate::app::word_diff::Unit::Words),
            diff_scroll: UniformListScrollHandle::new(),
            diff_drag: false,
            diff_open: None,
            diff_error: None,
            diff_loading: false,
            _diff_task: None,
            _commit_task: None,
            tree_view: false,
            splitter: None,
            live_layout: None,
            panels: layout::panels(1280., &Default::default()),
            sidebar_peek: false,
            compact: false,
            narrow: false,
            graph_cols: GraphColumn::ALL.to_vec(),
            graph_width: graph_view::cell_width(1),
            graph_mode: layout::GraphMode::Full { margin: 0. },
            graph_h: ScrollHandle::new(),
            toolbar_h: ScrollHandle::new(),
            diff_head_h: ScrollHandle::new(),
            diff_extra_scroll: ScrollHandle::new(),
            linked_worktree: false,
            wip_chosen: false,
            open_folders: HashMap::new(),
            all_files: false,
            all_files_list: None,
            diff_patch: None,
            commit_box,
            busy: false,
            op_error: None,
            ai_found: Default::default(),
            ai_status: None,
            ai_draft: None,
            refresh_pending: false,
            progress_done: None,
            view_search: None,
            hovered_row: None,
            line_selection: None,
            hovered_refs: None,
            refs_held: false,
            progress: None,
            _progress_task: None,
            _fetch_task: None,
            op_notice: None,
            bisect_first: None,
            hook_failure: None,
            rebase: None,
            marked: Vec::new(),
            conflict: None,
            pr_filter: Default::default(),
            collapsed: Default::default(),
            closed_folders: Default::default(),
            side_list: ListState::new(0, ListAlignment::Top, px(200.)),
            side_rows: Default::default(),
            menu_row: None,
            pr_view: None,
            _gh_task: None,
            search: None,
            explore: None,
            pending_jump: None,
            repo_page: None,
            diff_extra: None,
            nav: Default::default(),
            navigating: false,
            palette: None,
            sheet: false,
            settings_page: None,
            accounts_info: Default::default(),
            signin_flow: None,
            publish_flow: None,
            updates_page: None,
            welcome: None,
            graph_focus: cx.focus_handle(),
            files_focus: cx.focus_handle(),
            diff_focus: cx.focus_handle(),
            sheet_focus: cx.focus_handle(),
            editor: None,
            editor_leave: None,
            last_edited: None,
            window_handle: None,
            sheet_query: None,
            diff_find: None,
            whole_file: false,
            diff_rendered: false,
            diff_render: None,
            _subs: Vec::new(),
        };
        // Settings are shared by every window: follow changes made in any of them.
        this._subs
            .push(cx.observe_global::<app_state::AppState>(|this, cx| {
                let s = app_state::settings(cx);
                if *s != this.settings {
                    let interval = s.fetch_interval_minutes != this.settings.fetch_interval_minutes;
                    // A changed provider override re-reads which forge each remote is on.
                    let refs = s.show_private_refs != this.settings.show_private_refs
                        || s.forge_hosts != this.settings.forge_hosts;
                    if s.forge_hosts != this.settings.forge_hosts
                        && let Some(st) = this.repo.as_mut()
                    {
                        st.github = Default::default();
                    }
                    this.settings = s.clone();
                    if interval {
                        this.schedule_background_fetch(cx);
                    }
                    if refs {
                        this.refresh_soon_local(cx);
                    }
                    cx.notify();
                }
            }));
        // Leave the shared repository list when the tab closes.
        this._subs.push(cx.on_release(|this, cx| {
            if let Some(root) = this.root() {
                app_state::release_repo(&root, this.id, cx);
            }
        }));
        this.start_github_timer(window, cx);
        // A tab opened for a folder (session restore, a moved tab) opens it even when another
        // window shows it too; asking to open is what brings an open one forward.
        match initial {
            Some(path) => this.open_with(path, false, cx),
            None if app_state::take_first_launch(cx) => this.open_welcome(window, cx),
            None => {}
        }
        this
    }

    /// Opens a repository here, unless it is already open in another tab or window: that one is
    /// brought forward instead.
    fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.open_with(path, true, cx);
    }

    /// Opens a repository here; `focus_existing` brings forward another view of it instead.
    fn open_with(&mut self, path: PathBuf, focus_existing: bool, cx: &mut Context<Self>) {
        // Opening asks git (a rev-parse): awaited, so the UI thread never waits on it.
        let (git, log) = (self.settings.git(), self.log.clone());
        cx.spawn(async move |this, cx| {
            let result = Repo::open(&git, &path, &log).await;
            let _ = this.update(cx, |this, cx| this.opened(path, focus_existing, result, cx));
        })
        .detach();
    }

    /// The answer to [`Self::open_with`]: shows the repository, or why it could not open.
    fn opened(
        &mut self,
        path: PathBuf,
        focus_existing: bool,
        result: Result<Repo, GitError>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(repo) => {
                if focus_existing
                    && self.root().as_deref() != Some(repo.root.as_path())
                    && let Some(other) = app_state::open_view(&repo.root, self.id, cx)
                {
                    let root = repo.root.clone();
                    cx.defer(move |cx| {
                        if !app_state::focus_view(&other, cx) {
                            tracing::warn!("{} is open but in no window", root.display());
                        }
                    });
                    cx.emit(TabEvent::Duplicate);
                    return;
                }
                let root = repo.root.clone();
                self.linked_worktree = crate::git::worktree::is_linked(&root);
                app_state::update_settings(cx, |s| s.touch_recent(&root));
                if let Some(old) = self.root() {
                    app_state::release_repo(&old, self.id, cx);
                }
                app_state::acquire_repo(&root, cx.entity().downgrade(), cx);
                // Backups past their 30 days go at the first open of each repository per run.
                if cx
                    .global_mut::<app_state::AppState>()
                    .backups_pruned
                    .insert(root.clone())
                {
                    let r = repo.clone();
                    cx.spawn(async move |_, _| {
                        if let Err(e) = r.prune_backups().await {
                            tracing::warn!("pruning backups: {e}");
                        }
                    })
                    .detach();
                }
                self.open_error = None;
                self.pr_view = None;
                self.explore = None;
                self.search = None;
                self.pending_jump = None;
                self.repo_page = None;
                self.settings_page = None;
                self.nav.clear();
                let prefs = app_state::settings(cx).repo(&root);
                // Another worktree of the repository already open here shares its commits,
                // branches and remotes: keep them on screen and swap only what belongs to the
                // folder, so the switch feels like a checkout rather than a reopen (maintainer,
                // 2026-12-18). The refresh below brings the new folder's status and HEAD.
                let sibling = self.repo.take().filter(|s| {
                    s.worktrees
                        .iter()
                        .any(|w| crate::git::worktree::same_path(&w.path, &root))
                });
                let state = match sibling {
                    Some(mut state) => {
                        state.repo = repo;
                        state.status = None;
                        state.in_progress = None;
                        state.resolved.clear();
                        state.selection = Selection::WorkingTree;
                        state
                    }
                    None => {
                        self.pr_filter = prefs.pr_filter;
                        self.collapsed = prefs.collapsed.iter().cloned().collect();
                        let mut state = RepoState::new(repo);
                        state.pinned_branch = prefs.pinned_branch;
                        state
                    }
                };
                self.wip_chosen = false;
                self.repo = Some(state);
                self.follow_terminal_account(cx);
                self.refresh(cx);
                self.schedule_background_fetch(cx);
                // N3c: a large repository gets one quiet line about making git faster.
                if !self.repo.as_ref().is_some_and(|s| s.repo.bare) {
                    self.check_large(cx);
                }
                cx.emit(TabEvent::Changed);
            }
            Err(e) => {
                self.open_error = Some(match e {
                    GitError::Failed { stderr, .. } => format!("{}: {stderr}", path.display()),
                    other => other.to_string(),
                });
            }
        }
        cx.notify();
    }

    /// This tab's command log.
    pub fn command_log(&self) -> CommandLog {
        self.log.clone()
    }

    /// The open repository's folder.
    pub fn root(&self) -> Option<PathBuf> {
        self.repo.as_ref().map(|s| s.repo.root.clone())
    }

    /// What the tab shows: the repository's name, or "New tab".
    /// The tab shows a worktree icon: this tab is a linked worktree.
    pub fn is_linked_worktree(&self) -> bool {
        self.repo.is_some() && self.linked_worktree
    }

    pub fn tab_title(&self) -> String {
        self.repo
            .as_ref()
            .map_or(s::NEW_TAB.to_string(), |s| s.repo.name())
    }

    /// Gives this tab the keyboard.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.welcome {
            Some(w) => window.focus(&w.focus, cx),
            None => window.focus(&self.focus, cx),
        }
    }

    /// Re-reads status, refs and the first graph page off the UI thread.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        // A clean editor follows the file on disk (the watcher that called this saw a change).
        self.reload_editor(false, cx);
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        if state.refreshing {
            return;
        }
        state.refreshing = true;
        let repo = state.repo.clone();
        let refreshed_root = repo.root.clone();
        let mut walk = state.walk.clone();
        walk.private_refs = self.settings.show_private_refs;
        let legacy_stacks = self.settings.repo(&repo.root).stacks;
        let forge_hosts = self.settings.forge_hosts.clone();
        cx.spawn(async move |this, cx| {
            let result = async move {
                // The reads are independent but for stashes -> graph page -> count and
                // status -> extras, so each chain is its own future and all of them are
                // awaited together: a git process costs ~100 ms to start on Windows, and one
                // after another they made opening a large repository take seconds (plan
                // `performance`). Awaiting holds no thread while git runs (plan `async`).
                let repo = &repo;
                let stacks = repo.migrate_stacks(&legacy_stacks);
                let status = async {
                    let st = repo.status().await?;
                    let extras = worktrees::read_extras(repo, &st).await;
                    Ok::<_, GitError>((st, extras))
                };
                let refs = repo.refs();
                let config = repo.remote_config();
                let history = history::read_state(repo);
                let chain = async {
                    let stashes = repo.stashes().await?;
                    let started = std::time::Instant::now();
                    let (commits, listed) = repo.graph_page(&walk, 0, PAGE, &stashes).await?;
                    let slow =
                        started.elapsed() > SLOW_FIRST_PAGE && !repo.has_commit_graph().await;
                    // A full first page means more to come: count it all for the
                    // scrollbar.
                    let total = if listed == PAGE {
                        repo.graph_total(&walk, &stashes).await.ok()
                    } else {
                        None
                    };
                    Ok::<_, GitError>((stashes, (commits, listed, total), slow))
                };
                use smol::future::zip;
                let (((stacks, status), (refs, config)), (chain, history)) = zip(
                    zip(zip(stacks, status), zip(refs, config)),
                    zip(chain, history),
                )
                .await;
                let (status, extras) = status?;
                let refs = refs?;
                let config = config?;
                let (stashes, page, slow) = chain?;
                let history = history?;
                let owners: HashMap<String, String> = config
                    .urls
                    .iter()
                    .filter_map(|(name, url)| {
                        Some((name.clone(), avatar::github_owner_from_url(url)?))
                    })
                    .collect();
                let forge = crate::git::repo::origin_forge_in(&config, &forge_hosts);
                let github =
                    (forge.kind == crate::forge::ForgeKind::GitHub).then(|| forge.repo.clone());
                let github = (
                    github,
                    forge,
                    crate::git::repo::remote_forges_in(&config, &forge_hosts),
                );
                let remotes = config.names;
                Ok::<_, GitError>((
                    (status, extras),
                    (refs, stashes, stacks, legacy_stacks),
                    (remotes, owners),
                    page,
                    slow,
                    github,
                    history,
                ))
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                // A tab may have opened another repository while the read/import ran.
                if this.root().as_ref() != Some(&refreshed_root) {
                    return;
                }
                let mut start_speedup = false;
                let mut read_accounts = false;
                let mut show_head = None;
                let wip_chosen = this.wip_chosen;
                if let Some(state) = this.repo.as_mut() {
                    state.refreshing = false;
                    match result {
                        Ok((
                            (status, extras),
                            (refs, stashes, stacks, legacy_stacks),
                            (remotes, owners),
                            (commits, listed, total),
                            slow,
                            github,
                            history,
                        )) => {
                            state.suggest_commit_graph = slow;
                            if state
                                .should_speed_up(slow, app_state::settings(cx).auto_commit_graph)
                            {
                                state.speedup = Speedup::Running;
                                start_speedup = true;
                            }
                            (state.github_repo, state.forge, state.remote_forges) = github;
                            read_accounts = app_state::accounts_unasked(&state.forge, cx);
                            let keep = state.selected_commit().map(|c| c.id.clone());
                            state.status = Some(status);
                            state.set_refs(refs, stashes);
                            match stacks {
                                Ok(stacks) => {
                                    state.stacks = stacks;
                                    if !legacy_stacks.is_empty() {
                                        let root = state.repo.root.clone();
                                        app_state::update_settings(cx, |settings| {
                                            settings.update_repo(&root, |p| {
                                                if p.stacks == legacy_stacks {
                                                    p.stacks.clear();
                                                }
                                            });
                                        });
                                    }
                                }
                                Err(e) => {
                                    state.stacks.clear();
                                    this.op_error = Some(e.to_string());
                                }
                            }
                            state.remotes = remotes;
                            state.remote_owners = owners;
                            history.apply(state);
                            extras.apply(state);
                            // Another tab may have pinned or unpinned a branch.
                            state.pinned_branch =
                                app_state::settings(cx).repo(&state.repo.root).pinned_branch;
                            state.reset_graph(commits, listed);
                            state.total = total;
                            if let Some(id) = keep
                                && let Some(i) = state.commits.iter().position(|c| c.id == id)
                            {
                                state.selection = Selection::Commit(i);
                            }
                            // The working tree is shown only when picked and still in flight;
                            // otherwise the checked-out commit.
                            if matches!(state.selection, Selection::WorkingTree)
                                && (!wip_chosen || state.wip_hidden())
                            {
                                show_head = state
                                    .status
                                    .as_ref()
                                    .and_then(|s| s.branch.oid.clone())
                                    .and_then(|id| state.commits.iter().position(|c| c.id == id));
                            }
                            state.error = None;
                        }
                        Err(e) => state.error = Some(e.to_string()),
                    }
                }
                if let Some(i) = show_head {
                    this.select(Selection::Commit(i), cx);
                }
                this.request_owner_pictures(cx);
                if start_speedup {
                    this.speed_up_history(cx);
                }
                if read_accounts {
                    app_state::read_gh_accounts(cx);
                }
                // The first read of GitHub for this repo; later ones come from the focused
                // window's timer, a fetch or the section's refresh button.
                if this
                    .repo
                    .as_ref()
                    .is_some_and(|s| s.github.availability.is_none())
                {
                    this.refresh_github(false, cx);
                }
                this.read_signatures(cx);
                if this.progress_done.is_some() && !this.refresh_pending {
                    this.clear_done_later(cx);
                }
                if std::mem::take(&mut this.refresh_pending) {
                    this.refresh(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        if state.loading_page || !state.more || state.refreshing {
            return;
        }
        state.loading_page = true;
        let repo = state.repo.clone();
        let skip = state.listed;
        let stashes = state.stashes.clone();
        let mut walk = state.walk.clone();
        walk.private_refs = self.settings.show_private_refs;
        cx.spawn(async move |this, cx| {
            let result = async move { repo.graph_page(&walk, skip, PAGE, &stashes).await }.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.repo.as_mut() {
                    state.loading_page = false;
                    // A refresh in between reset the graph: this page no longer lines up.
                    if state.listed != skip {
                        return;
                    }
                    match result {
                        Ok((commits, listed)) => state.append_page(commits, listed),
                        Err(e) => state.error = Some(e.to_string()),
                    }
                }
                this.read_signatures(cx);
                this.continue_jump(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn on_open(&mut self, _: &OpenRepo, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(s::OPEN_PROMPT.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| this.open(path, cx));
            }
        })
        .detach();
    }

    fn start_autoscroll(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.autoscroll = Some(AutoScroll::new(at));
        let handle = self.graph_scroll.clone();
        self._autoscroll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let alive = this.update(cx, |this, cx| {
                    let Some(auto) = this.autoscroll else {
                        return false;
                    };
                    let step = auto.step();
                    if step != 0. {
                        let base = handle.0.borrow().base_handle.clone();
                        let offset = base.offset();
                        let y = autoscroll::apply(offset.y, step, base.max_offset().y);
                        base.set_offset(point(offset.x, y));
                        cx.notify();
                    }
                    true
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn stop_autoscroll(&mut self, cx: &mut Context<Self>) {
        if self.autoscroll.take().is_some() {
            self._autoscroll_task = None;
            cx.notify();
        }
    }

    fn on_stop_autoscroll(&mut self, _: &StopAutoScroll, _: &mut Window, cx: &mut Context<Self>) {
        self.stop_autoscroll(cx);
    }

    /// Marks graph rows for actions on several commits: Ctrl (Cmd) toggles one, Shift marks the
    /// run from the selected row; a plain click clears the marks.
    fn mark(&mut self, ix: usize, toggle: bool, range: bool) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if ix == 0 {
            self.marked.clear();
            return;
        }
        let id = state.commits[ix - 1].id.clone();
        let current = match state.selection {
            Selection::Commit(i) => state.commits.get(i).map(|c| (i, c.id.clone())),
            Selection::WorkingTree => None,
        };
        if range && let Some((i, _)) = current {
            let (a, b) = if i < ix - 1 { (i, ix - 1) } else { (ix - 1, i) };
            self.marked = state.commits[a..=b].iter().map(|c| c.id.clone()).collect();
        } else if toggle {
            if self.marked.is_empty()
                && let Some((_, cur)) = current
            {
                self.marked.push(cur);
            }
            if let Some(p) = self.marked.iter().position(|m| *m == id) {
                self.marked.remove(p);
            } else {
                self.marked.push(id);
            }
        } else {
            self.marked = vec![id];
        }
    }

    /// Changes the selected row: closes any open diff and loads the commit's files.
    fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        self.close_diff(cx);
        self.close_conflict(cx);
        self.wip_chosen = matches!(selection, Selection::WorkingTree);
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        state.selection = selection;
        let Some(commit) = state.selected_commit() else {
            cx.notify();
            return;
        };
        let id = commit.id.clone();
        self.record_visit(id.clone());
        // Another commit's tree starts closed again.
        self.open_folders
            .retain(|(list, _), _| *list != "cfile" && *list != "afile");
        if self.all_files {
            self.load_all_files(id.clone(), cx);
        }
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        if state.commit_files.as_ref().is_some_and(|(c, _)| *c == id) {
            cx.notify();
            return;
        }
        state.commit_files = None;
        let repo = state.repo.clone();
        self._commit_task = Some(cx.spawn(async move |this, cx| {
            let (files, message, sigs) = {
                let id = id.clone();
                async move {
                    (
                        repo.commit_files(&id).await,
                        repo.commit_message(&id).await,
                        repo.signatures(std::slice::from_ref(&id)).await,
                    )
                }
                .await
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.repo.as_mut()
                    && state.selected_commit().is_some_and(|c| c.id == id)
                {
                    if let Ok(m) = message {
                        state.commit_message = Some((id.clone(), m));
                    }
                    if let Ok(found) = sigs {
                        state.sigs.extend(found);
                    }
                    match files {
                        Ok(f) => state.commit_files = Some((id, f)),
                        Err(e) => state.error = Some(e.to_string()),
                    }
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    /// Writes git's commit-graph cache for a repository whose history loads slowly, then reloads
    /// the graph. Skipped (the suggestion stays) where `Repo::may_write_commit_graph` says no.
    fn speed_up_history(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        cx.spawn(async move |this, cx| {
            let result = async move {
                if !repo.may_write_commit_graph().await {
                    return None;
                }
                Some(repo.write_commit_graph().await.map_err(|e| e.to_string()))
            }
            .await;
            let done = matches!(result, Some(Ok(())));
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.repo.as_mut() {
                    state.speedup = match result {
                        None => Speedup::Skipped,
                        Some(Ok(())) => Speedup::Done,
                        Some(Err(e)) => Speedup::Failed(e),
                    };
                }
                if done {
                    this.refresh(cx);
                }
                cx.notify();
            });
            if done {
                // "History will now load faster" stays a few seconds.
                cx.background_executor().timer(Duration::from_secs(6)).await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(state) = this.repo.as_mut()
                        && state.speedup == Speedup::Done
                    {
                        state.speedup = Speedup::Skipped;
                        state.suggest_commit_graph = false;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// Reads every file at commit `id` for the "All files" view of its file panel.
    fn load_all_files(&mut self, id: String, cx: &mut Context<Self>) {
        if self.all_files_list.as_ref().is_some_and(|(c, _)| *c == id) {
            return;
        }
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        self.all_files_list = None;
        cx.spawn(async move |this, cx| {
            let list = {
                let id = id.clone();
                async move { repo.tree_files(&id).await }
                    .await
                    .map_err(|e| e.to_string())
            };
            let _ = this.update(cx, |this, cx| {
                let current = this
                    .repo
                    .as_ref()
                    .and_then(|s| s.selected_commit())
                    .is_some_and(|c| c.id == id);
                if current {
                    this.all_files_list = Some((id, list));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Opens or closes every folder of the file trees on screen (keys Right / Left in the file
    /// list). Closing forgets the user's choices, so every folder starts closed again.
    fn set_all_folders(&mut self, open: bool, cx: &mut Context<Self>) {
        if !open {
            self.open_folders.clear();
            cx.notify();
            return;
        }
        let mut paths: Vec<String> = Vec::new();
        if let Some(state) = self.repo.as_ref() {
            if let Some((_, files)) = &state.commit_files {
                paths.extend(files.iter().map(|f| f.path.clone()));
            }
            if let Some(st) = &state.status {
                paths.extend(st.files.iter().map(|f| f.path.clone()));
            }
        }
        if let Some((_, Ok(list))) = &self.all_files_list {
            paths.extend(list.iter().cloned());
        }
        for p in paths {
            let mut dir = p.as_str();
            while let Some((parent, _)) = dir.rsplit_once('/') {
                for list in ["cfile", "afile", "unstaged", "staged", "conflicted"] {
                    self.open_folders.insert((list, parent.to_string()), true);
                }
                dir = parent;
            }
        }
        cx.notify();
    }

    /// Switches a commit's file panel between its changed files and every file at it.
    fn set_all_files(&mut self, on: bool, cx: &mut Context<Self>) {
        self.all_files = on;
        if on
            && let Some(id) = self
                .repo
                .as_ref()
                .and_then(|s| s.selected_commit())
                .map(|c| c.id.clone())
        {
            self.load_all_files(id, cx);
        }
        cx.notify();
    }

    /// Shows one file's diff in place of the graph.
    fn open_diff(&mut self, source: PatchSource, cx: &mut Context<Self>) {
        // Another file's diff takes the editor's place: unsaved edits are asked about first.
        if self.editor.is_some() && self.diff_open.as_ref() != Some(&source) {
            if self.editor_dirty() {
                self.ask_leave_later(Box::new(move |this, _, cx| this.open_diff(source, cx)), cx);
                return;
            }
            self.editor = None;
        }
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        // A reload of the same file keeps what is shown until the new patch arrives.
        let reload = self.diff_open.as_ref() == Some(&source);
        let context = self.patch_context();
        self.diff_open = Some(source.clone());
        self.diff_error = None;
        self.diff_loading = true;
        self.line_selection = None;
        if !reload {
            self.diff_patch = None;
            self.diff_rows = None;
            self.diff_shown = None;
            self.diff_scroll = UniformListScrollHandle::new();
        }
        let ws = self.diff_ws();
        let unit = self.diff_words;
        let started = std::time::Instant::now();
        self._diff_task = Some(cx.spawn(async move |this, cx| {
            let wanted = source.clone();
            // The read is awaited (no thread waits on git); parsing a large patch and laying out
            // its rows is real work, so that alone runs on the background pool.
            let read = repo.patch_with_context(&source, context, ws).await;
            let patch = match read {
                Err(e) => Err(e),
                Ok(text) => Ok(cx
                    .background_spawn(async move {
                        let fp = crate::git::patch::FilePatch::parse(&text);
                        let rows = fp
                            .as_ref()
                            .ok()
                            .map(|p| crate::app::diff_rows::DiffRows::build(p, unit));
                        (text, fp, rows)
                    })
                    .await),
            };
            let _ = this.update(cx, |this, cx| {
                if this.diff_open.as_ref() != Some(&wanted) {
                    return; // Another file was opened meanwhile.
                }
                this.diff_loading = false;
                match patch {
                    Ok((text, fp, rows)) => {
                        use crate::git::patch::PatchError;
                        let binary = matches!(fp, Err(PatchError::Binary));
                        this.load_diff_extra(&wanted, &text, binary, cx);
                        match fp {
                            Ok(fp) => {
                                // Hunk and line staging need git's own hunks, not the whole file.
                                this.diff_patch = (!this.whole_file).then(|| fp.clone());
                                this.diff_shown = Some(std::rc::Rc::new(fp));
                                this.diff_rows = rows.map(std::rc::Rc::new);
                            }
                            // Nothing to draw: a binary file, a mode change, an empty file.
                            Err(PatchError::Empty | PatchError::Binary) => {
                                this.diff_patch = None;
                                this.diff_shown = None;
                                this.diff_rows = None;
                            }
                            Err(e) => this.diff_error = Some(e.to_string()),
                        }
                        this.update_diff_find(cx);
                    }
                    Err(e) => this.diff_error = Some(e.to_string()),
                }
                tracing::debug!(target: "git_eze::timing", "diff ready in {:?}", started.elapsed());
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn close_diff(&mut self, cx: &mut Context<Self>) {
        self.diff_extra = None;
        self.diff_find = None;
        if self.diff_open.take().is_some() {
            self.diff_patch = None;
            self.diff_rows = None;
            self.diff_shown = None;
            self.line_selection = None;
            cx.notify();
        }
    }

    /// Starts fetching pictures for authors not seen yet (visible rows only).
    fn request_avatars(&mut self, wanted: Vec<(String, String)>, cx: &mut Context<Self>) {
        if self.settings.no_avatars {
            return;
        }
        let Some(dir) = avatar::cache_dir() else {
            return;
        };
        let github_repo = self.repo.as_ref().and_then(|s| s.github_repo.clone());
        let gh = self.repo.as_ref().map(|s| {
            // As the repository's own GitHub account (D15), like every other gh call for it.
            crate::forge::github::accounts::runner_in(
                self.settings.gh(),
                &s.repo.root,
                self.log.clone(),
                self.gh_config_dir(cx).as_deref(),
            )
        });
        for (email, commit) in wanted {
            if !self.avatars.begin(&email) {
                continue;
            }
            let lookup = Lookup {
                email,
                commit,
                github_repo: github_repo.clone(),
            };
            let (avatars, gh, dir) = (self.avatars.clone(), gh.clone(), dir.clone());
            cx.spawn(async move |this, cx| {
                let result = {
                    let lookup = lookup.clone();
                    async move { avatar::resolve(&lookup, gh.as_ref(), &dir).await }.await
                };
                avatars.finish(&lookup.email, result);
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
    }

    /// Starts fetching each GitHub remote owner's picture once (cached on disk, off with
    /// `no_avatars`).
    fn request_owner_pictures(&mut self, cx: &mut Context<Self>) {
        if self.settings.no_avatars {
            return;
        }
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let owners: Vec<String> = state.remote_owners.values().cloned().collect();
        for owner in owners {
            self.request_owner_picture(owner, cx);
        }
    }

    /// Starts fetching one GitHub owner's (or account's) picture once (off with `no_avatars`).
    pub(super) fn request_owner_picture(&mut self, owner: String, cx: &mut Context<Self>) {
        let Some(dir) = avatar::cache_dir() else {
            return;
        };
        if self.settings.no_avatars {
            return;
        }
        let key = avatar::owner_key(&owner);
        if !self.avatars.begin(&key) {
            return;
        }
        let avatars = self.avatars.clone();
        cx.spawn(async move |this, cx| {
            let result = async move { avatar::resolve_owner(&owner, &dir).await }.await;
            avatars.finish(&key, result);
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// The remote pictures loaded so far, by remote name.
    pub(super) fn remote_pics(&self) -> RemotePics {
        let Some(state) = self.repo.as_ref() else {
            return RemotePics::new();
        };
        state
            .remote_owners
            .iter()
            .filter_map(
                |(remote, owner)| match self.avatars.get(&avatar::owner_key(owner)) {
                    Some(Avatar::Image(path)) => Some((remote.clone(), path)),
                    _ => None,
                },
            )
            .collect()
    }

    fn on_refresh(&mut self, _: &Refresh, _: &mut Window, cx: &mut Context<Self>) {
        self.refresh(cx);
    }

    fn on_toggle_log(&mut self, _: &ToggleLog, _: &mut Window, cx: &mut Context<Self>) {
        self.show_log = !self.show_log;
        cx.notify();
    }

    fn on_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        self.step(1, cx);
    }

    fn on_prev(&mut self, _: &SelectPrev, _: &mut Window, cx: &mut Context<Self>) {
        self.step(-1, cx);
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        if let Some(state) = self.repo.as_mut() {
            state.move_selection(delta);
            let selection = state.selection;
            let ix = match selection {
                Selection::WorkingTree => 0,
                Selection::Commit(i) => i + 1,
            };
            let at = ix.saturating_sub(state.wip_offset());
            self.graph_scroll
                .scroll_to_item(at, ScrollStrategy::Nearest);
            self.select(selection, cx);
        }
    }
}

fn window_focus(window: &mut Window, handle: &FocusHandle, cx: &mut App) {
    window.focus(handle, cx);
}

impl Tab {
    /// A repository is open and no write is running: keyboard commands for writes may go.
    fn can_act(&self) -> bool {
        self.repo.is_some() && !self.busy
    }
}

impl Render for Tab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(q) = self.view_search.take() {
            self.restore_view_search(q, window, cx);
        }
        if self.poll_videos(cx) {
            window.request_animation_frame();
        }
        let theme = cx.theme().clone();
        self.window_handle = Some(window.window_handle());
        let width = crate::ui::zoom::unzoom(window.viewport_size().width);
        self.compact = width < layout::COMPACT;
        self.narrow = width < layout::NARROW;
        self.welcome_follow_repo();
        let body = if self.updates_page.is_some() {
            self.render_updates_page(cx)
        } else if self.settings_page.is_some() {
            self.render_settings_page(cx)
        } else if self.repo.is_some() {
            self.render_repo(window, cx).into_any_element()
        } else {
            self.render_welcome(cx).into_any_element()
        };
        let mut overlays = self.render_overlays(window, cx);
        overlays.extend(self.render_welcome_flow(cx));
        div()
            .id("tab")
            .track_focus(&self.focus)
            // Labels held open for a menu collapse once it has closed and the pointer moves.
            .on_mouse_move(cx.listener(|this, _: &MouseMoveEvent, window, cx| {
                if this.refs_held && !crate::ui::menus::any_open(window, cx) {
                    this.refs_held = false;
                    this.hovered_refs = None;
                    cx.notify();
                }
            }))
            .key_context("Tab")
            .on_action(cx.listener(Self::on_open))
            .on_action(cx.listener(Self::on_refresh))
            .on_action(cx.listener(Self::on_toggle_log))
            .on_action(cx.listener(Self::on_toggle_timeline))
            .on_action(cx.listener(Self::on_stop_autoscroll))
            .on_action(cx.listener(Self::on_commit))
            .on_action(cx.listener(Self::on_stage_and_commit))
            .on_action(cx.listener(Self::on_ai_commit_message))
            .on_action(cx.listener(Self::on_ai_review))
            .on_action(cx.listener(Self::on_ai_explain_commit))
            .on_action(cx.listener(Self::on_ai_release_notes))
            .on_action(cx.listener(Self::on_ai_accept_message))
            .on_action(cx.listener(Self::on_ai_discard_message))
            .on_action(cx.listener(Self::on_stage_all))
            .on_action(cx.listener(Self::on_unstage_all))
            .on_action(cx.listener(|this, _: &Undo, w, cx| this.undo(w, cx)))
            .on_action(cx.listener(|this, _: &Redo, w, cx| this.redo(w, cx)))
            .on_action(cx.listener(|this, _: &OpenSearch, w, cx| this.open_search(w, cx)))
            .on_action(cx.listener(|this, _: &SearchNext, _, cx| this.search_step(1, cx)))
            .on_action(cx.listener(|this, _: &SearchPrev, _, cx| this.search_step(-1, cx)))
            .on_action(cx.listener(|this, _: &CommandPalette, w, cx| {
                this.open_palette(tools::PaletteKind::Commands, w, cx)
            }))
            .on_action(cx.listener(|this, _: &NewRepo, w, cx| this.new_repo_dialog(w, cx)))
            .on_action(cx.listener(|this, _: &SwitchRepo, w, cx| {
                this.open_palette(tools::PaletteKind::Repos, w, cx)
            }))
            .on_action(cx.listener(|this, _: &ShortcutSheet, w, cx| this.toggle_sheet(w, cx)))
            .on_action(cx.listener(|this, _: &GoBack, _, cx| this.go(false, cx)))
            .on_action(cx.listener(|this, _: &GoForward, _, cx| this.go(true, cx)))
            .on_action(cx.listener(|this, _: &FocusGraph, w, cx| this.focus_pane(0, w, cx)))
            .on_action(cx.listener(|this, _: &FocusFiles, w, cx| this.focus_pane(1, w, cx)))
            .on_action(cx.listener(|this, _: &FocusDiff, w, cx| this.focus_pane(2, w, cx)))
            .on_action(cx.listener(|this, _: &FileNext, _, cx| this.step_file(1, cx)))
            .on_action(cx.listener(|this, _: &FilePrev, _, cx| this.step_file(-1, cx)))
            .on_action(cx.listener(|this, _: &OpenFile, _, cx| this.step_file(0, cx)))
            .on_action(cx.listener(|this, _: &CloseDiff, w, cx| {
                this.close_diff(cx);
                window_focus(w, &this.graph_focus, cx);
            }))
            .on_action(cx.listener(|this, _: &FindInDiff, w, cx| this.open_diff_find(w, cx)))
            .on_action(cx.listener(Self::on_edit_file))
            .on_action(cx.listener(Self::on_open_in_editor))
            .on_action(cx.listener(|this, _: &NextHunk, _, cx| this.step_hunk(true, cx)))
            .on_action(cx.listener(|this, _: &PrevHunk, _, cx| this.step_hunk(false, cx)))
            .on_action(cx.listener(|this, _: &CopyDiffLines, _, cx| this.copy_diff_lines(cx)))
            .on_action(cx.listener(|this, _: &ToggleIgnoreWhitespace, _, cx| {
                this.toggle_ignore_whitespace(cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleWholeFile, _, cx| this.toggle_whole_file(cx)))
            .on_action(cx.listener(|this, _: &ToggleRendered, _, cx| this.toggle_rendered(cx)))
            .on_action(
                cx.listener(|this, _: &CycleWordHighlight, _, cx| this.cycle_word_highlight(cx)),
            )
            .on_action(cx.listener(|this, _: &OpenSettings, w, cx| this.open_settings_page(w, cx)))
            .on_action(cx.listener(|this, _: &OpenUpdates, _, cx| this.open_updates_page(cx)))
            .on_action(cx.listener(|this, _: &ShowWelcome, w, cx| this.open_welcome(w, cx)))
            .on_action(
                cx.listener(|this, _: &SwitchAccount, w, cx| this.open_account_switcher(w, cx)),
            )
            .on_action(cx.listener(|this, _: &SignIn, w, cx| this.open_sign_in(None, w, cx)))
            .on_action(|_: &ToggleTheme, _, cx| tools::cycle_theme(cx))
            .on_action(|_: &ZoomIn, _, cx| tools::zoom(cx, true))
            .on_action(|_: &ZoomOut, _, cx| tools::zoom(cx, false))
            .on_action(|_: &ZoomReset, _, cx| {
                app_state::update_settings(cx, |s| s.ui_scale = crate::app::settings::DEFAULT_SCALE)
            })
            .on_action(cx.listener(|this, _: &Fetch, w, cx| {
                if this.can_act() {
                    this.fetch(w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &Pull, w, cx| {
                if this.can_act() {
                    let mode = this.settings.pull_mode;
                    this.pull(mode, w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &Push, w, cx| {
                if this.can_act() {
                    this.push(false, w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &NewBranch, w, cx| {
                if this.can_act() {
                    this.create_branch_at("HEAD".into(), w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &Stash, w, cx| {
                if this.can_act() {
                    this.stash(String::new(), true, w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &PopStash, w, cx| {
                if this.can_act() {
                    this.stash_pop("stash@{0}".into(), w, cx)
                }
            }))
            .on_action(
                cx.listener(|this, _: &ToggleFirstParent, _, cx| this.toggle_first_parent(cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleMergesOnly, _, cx| this.toggle_merges_only(cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(
                cx.listener(|this, _: &CollapseSections, _, cx| this.set_all_sections(false, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ExpandSections, _, cx| this.set_all_sections(true, cx)),
            )
            .on_action(
                cx.listener(|this, _: &CollapseFolders, _, cx| this.set_all_folders(false, cx)),
            )
            .on_action(cx.listener(|this, _: &ExpandFolders, _, cx| this.set_all_folders(true, cx)))
            .on_action(cx.listener(|this, _: &PrFilterAssigned, _, cx| {
                this.set_pr_filter(crate::app::github_state::PrFilter::Assigned, cx)
            }))
            .on_action(cx.listener(|this, _: &PrFilterReviewRequested, _, cx| {
                this.set_pr_filter(crate::app::github_state::PrFilter::ReviewRequested, cx)
            }))
            .on_action(cx.listener(|this, _: &PrFilterAll, _, cx| {
                this.set_pr_filter(crate::app::github_state::PrFilter::All, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenResolver, w, cx| {
                if let Some(p) = this.next_conflicted(None) {
                    this.open_conflict(p, w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ContinueOperation, w, cx| {
                if this.can_act() {
                    this.continue_current(w, cx)
                }
            }))
            .on_action(
                cx.listener(|this, _: &StageSelectedLines, w, cx| this.stage_selection(w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SelectLineDown, _, cx| this.step_line_selection(true, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SelectLineUp, _, cx| this.step_line_selection(false, cx)),
            )
            .on_action(cx.listener(|this, _: &PickCommitType, w, cx| {
                this.open_palette(tools::PaletteKind::CommitTypes, w, cx)
            }))
            .on_action(cx.listener(|this, _: &InsertIssueKey, w, cx| this.insert_issue_key(w, cx)))
            .on_action(
                cx.listener(|this, _: &UseCommitTemplate, w, cx| this.use_commit_template(w, cx)),
            )
            .on_action(cx.listener(|this, _: &SwitchView, w, cx| {
                this.open_palette(tools::PaletteKind::Views, w, cx)
            }))
            .on_action(cx.listener(|this, _: &SaveView, w, cx| this.save_view(w, cx)))
            .on_action(
                cx.listener(|this, _: &WhatHappened, w, cx| this.what_happened_in_diff(w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &CommentOnLine, w, cx| this.comment_on_lines(false, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SuggestChange, w, cx| this.comment_on_lines(true, w, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowNotices, w, cx| this.open_notices(w, cx)))
            .on_action(cx.listener(|this, _: &ChooseFolders, w, cx| this.open_sparse(w, cx)))
            .on_action(cx.listener(|this, _: &MakeFaster, w, cx| this.open_tunes(w, cx)))
            .on_action(cx.listener(|this, _: &SetUpSigning, w, cx| this.open_signing(w, cx)))
            .on_action(cx.listener(|this, _: &OpenWorkspaces, w, cx| this.open_repo_sets(w, cx)))
            .on_action(cx.listener(|this, _: &SaveWorkspace, w, cx| this.save_repo_set(w, cx)))
            .on_action(cx.listener(|this, _: &BisectGood, w, cx| {
                this.bisect_step(crate::git::bisect::Mark::Good, w, cx)
            }))
            .on_action(cx.listener(|this, _: &BisectBad, w, cx| {
                this.bisect_step(crate::git::bisect::Mark::Bad, w, cx)
            }))
            .on_action(cx.listener(|this, _: &BisectSkip, w, cx| {
                this.bisect_step(crate::git::bisect::Mark::Skip, w, cx)
            }))
            .on_action(cx.listener(|this, _: &BisectRun, w, cx| this.bisect_run(w, cx)))
            .on_action(cx.listener(|this, _: &BisectStop, w, cx| this.bisect_stop(w, cx)))
            .on_action(cx.listener(|this, _: &AbortOperation, w, cx| {
                if this.can_act() {
                    this.abort_current(w, cx)
                }
            }))
            // While autoscrolling, the pointer is followed anywhere in the window, and any button
            // press stops it (the middle button's own toggle is handled on the graph).
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if let Some(auto) = this.autoscroll.as_mut() {
                    auto.pointer = e.position;
                    cx.notify();
                }
            }))
            .capture_any_mouse_down(cx.listener(|this, e: &MouseDownEvent, _, cx| {
                if this.autoscroll.is_some() && e.button != MouseButton::Middle {
                    this.stop_autoscroll(cx);
                    cx.stop_propagation();
                }
            }))
            .when(self.autoscroll.is_some(), |d| {
                d.cursor(CursorStyle::ResizeUpDown)
            })
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_sm()
            .child(self.render_toolbar(cx))
            .child(div().flex_1().min_h_0().child(body))
            .when(self.show_timeline && self.repo.is_some(), |d| {
                d.child(self.render_timeline(cx))
            })
            .when(self.show_log, |d| d.child(self.render_log(cx)))
            .children(overlays)
            .when_some(self.autoscroll, |d, auto| {
                d.child(
                    div()
                        .absolute()
                        .left(auto.anchor.x - px(14.))
                        .top(auto.anchor.y - px(14.))
                        .size(px(28.))
                        .rounded_full()
                        .border_2()
                        .border_color(theme.muted_foreground)
                        .bg(theme.background.opacity(0.85))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(theme.muted_foreground)
                        .child("↕"),
                )
            })
    }
}

impl Tab {
    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mut title = s::APP_NAME.to_string();
        let mut branch = None;
        if let Some(state) = &self.repo {
            title = state.repo.name();
            if let Some(st) = &state.status {
                let name = st
                    .branch
                    .head
                    .clone()
                    .unwrap_or_else(|| s::DETACHED.to_string());
                let ab = if st.branch.upstream.is_some() {
                    format!("  ↑{} ↓{}", st.branch.ahead, st.branch.behind)
                } else {
                    String::new()
                };
                branch = Some(format!("{name}{ab}"));
            }
        }
        // A soft shade on an edge while buttons are hidden past it.
        let off = -f32::from(self.toolbar_h.offset().x);
        let max = f32::from(self.toolbar_h.max_offset().x);
        let shades = crate::ui::edges::shades(off > 0.5, off < max - 0.5, theme);
        let bar = div()
            .id("toolbar")
            // At high zoom even the icon-only toolbar is wider than the window: it scrolls
            // sideways rather than pushing Settings past the edge.
            .overflow_x_scroll()
            .track_scroll(&self.toolbar_h)
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .h(px(crate::ui::toolbar::bar_height(self.narrow)))
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.title_bar)
            .child(
                div()
                    .id("repo-switch")
                    .flex_shrink(1.)
                    .min_w(px(48.))
                    .max_w(px(220.))
                    .px_1()
                    .radius_box()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.list_hover))
                    // The repository picker's visible way in: the name with a caret, the
                    // tooltip naming the shortcut.
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        crate::ui::labels::clip_with_tip(
                            "repo-title",
                            title.clone(),
                            format!(
                                "{title}\n{}",
                                crate::ui::keymap::tip_with_keys("switch-repo")
                            ),
                        )
                        .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        icons::inline(icons::MENU_CARET)
                            .flex_none()
                            .text_color(theme.muted_foreground),
                    )
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.open_palette(tools::PaletteKind::Repos, w, cx)
                    })),
            )
            .children(branch.map(|b| {
                clip("branch-title", b)
                    .flex_shrink(1.)
                    .max_w(px(260.))
                    .text_color(theme.muted_foreground)
            }))
            .when(self.repo.is_some(), |d| {
                d.child(self.render_history_buttons(cx))
                    .child(crate::ui::toolbar::separator(cx))
                    .child(self.render_remote_buttons(cx))
                    .children(self.render_checks_button(cx))
            })
            .child(div().flex_1())
            .when(self.narrow, |d| d.child(self.render_more_menu(cx)))
            .when(!self.narrow, |d| d.child(self.render_open_button(cx)))
            .when(
                cx.global::<app_state::AppState>().settings.scale() != 100,
                |d| {
                    d.child(render_zoom_pill(
                        cx.global::<app_state::AppState>().settings.scale(),
                    ))
                },
            )
            .children(self.render_account_switcher(cx))
            .children(self.render_bell(cx))
            .child(self.render_updates_button(cx))
            .child(
                self.tool(
                    "app-settings",
                    crate::ui::icons::APP_SETTINGS,
                    s::SETTINGS_SHORT,
                )
                .tooltip(s::CMD_SETTINGS)
                .on_click(cx.listener(|this, _, w, cx| this.open_settings_page(w, cx))),
            )
            .when(!self.narrow && self.repo.is_some(), |d| {
                d.child(
                    self.tool("timeline", crate::ui::icons::TIMELINE, s::TB_TIMELINE)
                        .tooltip(s::CMD_TOGGLE_TIMELINE)
                        .selected(self.show_timeline)
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.on_toggle_timeline(&ToggleTimeline, w, cx)
                        })),
                )
            })
            .when(!self.narrow, |d| {
                d.child(
                    self.tool("log", crate::ui::icons::COMMAND_LOG, s::TB_LOG)
                        .tooltip(if self.show_log {
                            s::HIDE_LOG
                        } else {
                            s::SHOW_LOG
                        })
                        .selected(self.show_log)
                        .on_click(
                            cx.listener(|this, _, w, cx| this.on_toggle_log(&ToggleLog, w, cx)),
                        ),
                )
            });
        div().flex_none().relative().child(bar).children(shades)
    }

    /// The toolbar's one Open button (S4c): a click picks a folder to open; its caret (or a
    /// right-click) offers Open and Clone. Repository settings live in Settings' Repository group
    /// and Refresh on F5, so neither has a toolbar button of its own.
    fn render_open_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.entity().downgrade();
        self.tool("open", crate::ui::icons::OPEN_REPO, s::TB_OPEN)
            .tooltip(s::OPEN_REPO)
            .menu_tip(s::TB_OPEN_MENU)
            .on_click(cx.listener(|this, _, w, cx| this.on_open(&OpenRepo, w, cx)))
            .menu(move |menu, _, _| {
                let (w1, w2, w3) = (weak.clone(), weak.clone(), weak.clone());
                menu.item(
                    PopupMenuItem::new(s::OPEN_REPO)
                        .icon(crate::ui::icons::OPEN_REPO)
                        .on_click(move |_, w, cx| {
                            let _ = w1.update(cx, |t, cx| t.on_open(&OpenRepo, w, cx));
                        }),
                )
                .item(
                    PopupMenuItem::new(s::CLONE_MENU)
                        .icon(crate::ui::icons::CLONE)
                        .on_click(move |_, w, cx| {
                            let _ = w2.update(cx, |t, cx| t.clone_dialog(w, cx));
                        }),
                )
                .item(
                    PopupMenuItem::new(s::NEW_REPO_MENU)
                        .icon(crate::ui::icons::NEW_REPO)
                        .on_click(move |_, w, cx| {
                            let _ = w3.update(cx, |t, cx| t.new_repo_dialog(w, cx));
                        }),
                )
            })
    }

    /// On a narrow window: Open, Clone (the wide Open button's menu order) and the command log
    /// in one menu at the end of the toolbar.
    fn render_more_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::component::menu::DropdownMenu as _;
        let weak = cx.entity().downgrade();
        let log_label = if self.show_log {
            s::HIDE_LOG
        } else {
            s::SHOW_LOG
        };
        let height = px(crate::ui::toolbar::HEIGHT_NARROW);
        // Icon-only, so the square ghost (a bordered button's label padding pushed the icon out
        // of sight), on the same soft pill as the toolbar items beside it.
        let button = crate::ui::button::ghost("toolbar-more", crate::ui::button::Size::Regular)
            .icon(crate::ui::icons::MORE)
            .tooltip(s::TOOLBAR_MORE)
            .h(height)
            .min_w(px(40.))
            .dropdown_menu_with_anchor(
                Anchor::TopRight,
                crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                    let item =
                        |label: &'static str,
                         icon: IconName,
                         f: fn(&mut Tab, &mut Window, &mut Context<Tab>)| {
                            let weak = weak.clone();
                            PopupMenuItem::new(label)
                                .icon(icon)
                                .on_click(move |_, w, cx| {
                                    let _ = weak.update(cx, |t, cx| f(t, w, cx));
                                })
                        };
                    menu.item(item(
                        s::OPEN_REPO,
                        crate::ui::icons::OPEN_REPO,
                        |t, w, cx| t.on_open(&OpenRepo, w, cx),
                    ))
                    .item(item(s::CLONE_MENU, crate::ui::icons::CLONE, |t, w, cx| {
                        t.clone_dialog(w, cx)
                    }))
                    .item(item(
                        s::NEW_REPO_MENU,
                        crate::ui::icons::NEW_REPO,
                        |t, w, cx| t.new_repo_dialog(w, cx),
                    ))
                    .item(item(
                        log_label,
                        crate::ui::icons::COMMAND_LOG,
                        |t, w, cx| t.on_toggle_log(&ToggleLog, w, cx),
                    ))
                }),
            );
        div()
            .flex_none()
            .h(height)
            .radius_box()
            .overflow_hidden()
            .bg(cx.theme().secondary)
            .child(button)
    }

    /// The empty window (no repository open): Open, Clone and the recent repositories, nothing
    /// else (phase 18c). git's version shows only when git is missing or too old.
    fn render_welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        div()
            .id("empty-window")
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .p_4()
            .overflow_y_scrollbar()
            .child(img(app_icon()).size(px(72.)).flex_none())
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(s::APP_NAME),
            )
            .when_some(self.git_version.as_ref().err(), |d, e| {
                d.child(
                    div()
                        .max_w(rems(30.))
                        .text_color(theme.danger)
                        .child(e.clone()),
                )
            })
            .when_some(self.open_error.clone(), |d, e| {
                d.child(div().max_w(rems(30.)).text_color(theme.danger).child(e))
            })
            .child(self.open_buttons("empty", cx))
            .child(
                div()
                    .w(rems(24.))
                    .max_w_full()
                    .child(self.recent_list("empty-recent", 8, cx)),
            )
    }

    /// A toolbar button: its icon, and its label beside it (on a narrow window the label is the
    /// tooltip instead).
    pub(super) fn tool(
        &self,
        id: &'static str,
        icon: IconName,
        label: impl Into<SharedString>,
    ) -> crate::ui::toolbar::ToolbarButton {
        crate::ui::button::toolbar(id, icon, label, self.narrow)
    }

    /// The panel widths and graph columns: as being dragged, else as saved.
    pub(super) fn layout_prefs(&self, cx: &App) -> crate::app::settings::LayoutPrefs {
        if let Some(live) = &self.live_layout {
            return live.clone();
        }
        let st = app_state::settings(cx);
        // Column widths are remembered per repository; panels are shared by every window.
        match self.root().and_then(|r| st.repo(&r).columns) {
            Some(c) => st.layout.clone().with_columns(c),
            None => st.layout.clone(),
        }
    }

    /// Saves `prefs`: the panels for every window, the column widths for this repository too.
    pub(super) fn save_layout(
        &mut self,
        prefs: crate::app::settings::LayoutPrefs,
        cx: &mut Context<Self>,
    ) {
        let root = self.root();
        app_state::update_settings(cx, |s| {
            if let Some(root) = &root {
                s.update_repo(root, |p| p.columns = Some(prefs.columns()));
            }
            s.layout = prefs;
        });
    }

    /// Double-clicking a column's splitter fits the column to its widest cell among the loaded
    /// commits (the graph column goes back to fitting its lanes).
    fn auto_fit(&mut self, c: GraphColumn, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let theme = cx.theme().clone();
        let now = time::now();
        let commits = state.commits.iter().take(2000);
        let (texts, mono, extra): (Vec<String>, bool, f32) = match c {
            GraphColumn::Graph | GraphColumn::Message => (Vec::new(), false, 0.),
            GraphColumn::Author => (
                commits.map(|m| m.author_name.to_string()).collect(),
                false,
                0.,
            ),
            GraphColumn::Date => (
                commits
                    .map(|m| time::relative(m.author_time, now))
                    .collect(),
                false,
                0.,
            ),
            GraphColumn::Sha => (
                commits.map(|m| m.id.chars().take(8).collect()).collect(),
                true,
                0.,
            ),
            // A ref pill: its name plus its icons and padding.
            GraphColumn::Refs => (
                state
                    .refs_by_target
                    .values()
                    .flatten()
                    .map(|r| r.name.to_string())
                    .collect(),
                false,
                56.,
            ),
        };
        let mut style = window.text_style();
        if mono {
            style.font_family = theme.mono_font_family.clone();
        }
        let size = if mono {
            theme.font_size * 0.75
        } else {
            theme.font_size
        };
        let font = style.font();
        let widest = texts
            .into_iter()
            .map(|t| {
                let run = TextRun {
                    len: t.len(),
                    font: font.clone(),
                    color: theme.foreground,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                crate::ui::zoom::unzoom(
                    window
                        .text_system()
                        .shape_line(t.into(), size, &[run], None)
                        .width,
                )
            })
            .fold(0f32, f32::max);
        let mut prefs = self.layout_prefs(cx);
        let width = layout::fit_width(widest + extra);
        layout::Splitter {
            edge: layout::Edge::Column(c),
            start_x: 0.,
            start_width: width,
        }
        .apply(if c == GraphColumn::Graph { 0. } else { width }, &mut prefs);
        self.save_layout(prefs, cx);
        cx.notify();
    }

    /// The strip between two panels (or two column headers) that the mouse drags to resize.
    pub(super) fn splitter(
        &self,
        id: impl Into<ElementId>,
        edge: layout::Edge,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let dragging = self.splitter.is_some_and(|s| s.edge == edge);
        div()
            .id(id)
            .flex_none()
            .w(px(layout::SPLITTER))
            .h_full()
            .cursor_col_resize()
            .flex()
            .justify_center()
            // A visible 1 px rule in the middle of the wider grab area.
            .child(div().w(px(1.)).h_full().bg(theme.border))
            .when(dragging, |d| d.bg(theme.drag_border))
            .hover(|d| d.bg(theme.drag_border.opacity(0.6)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    // A double-click on a column's splitter fits the column to its content.
                    if let (2, layout::Edge::Column(c)) = (e.click_count, edge) {
                        this.auto_fit(c, window, cx);
                        return;
                    }
                    this.splitter = Some(layout::Splitter {
                        edge,
                        start_x: crate::ui::zoom::unzoom(e.position.x),
                        start_width: width,
                    });
                    // No stop_propagation: GPUI's own drag listener on this element must also
                    // see the press, or the drag never starts.
                }),
            )
            .on_drag(SplitDrag, |d, _, _, cx| cx.new(|_| d.clone()))
    }

    fn on_split_move(&mut self, e: &DragMoveEvent<SplitDrag>, cx: &mut Context<Self>) {
        let Some(s) = self.splitter else {
            return;
        };
        let w = s.width_at(crate::ui::zoom::unzoom(e.event.position.x));
        let mut prefs = self.layout_prefs(cx);
        s.apply(w, &mut prefs);
        self.live_layout = Some(prefs);
        cx.notify();
    }

    /// The drag ended: the new widths are saved for every window.
    fn end_split(&mut self, cx: &mut Context<Self>) {
        self.splitter = None;
        if let Some(prefs) = self.live_layout.take() {
            self.save_layout(prefs, cx);
        }
        cx.notify();
    }

    /// Folds or unfolds the left panel (on a narrow window, shows it in full for now).
    pub(super) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        let forced = self.panels.folded && !self.layout_prefs(cx).sidebar_folded;
        if forced || self.sidebar_peek {
            self.sidebar_peek = !self.sidebar_peek;
        } else {
            app_state::update_settings(cx, |s| s.layout.sidebar_folded = !s.layout.sidebar_folded);
        }
        cx.notify();
    }

    fn render_repo(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = crate::ui::zoom::unzoom(window.viewport_size().width);
        let mut panels = layout::panels(width, &self.layout_prefs(cx));
        if self.sidebar_peek && panels.folded {
            panels.folded = false;
            panels.sidebar = self
                .layout_prefs(cx)
                .sidebar_width
                .clamp(layout::SIDEBAR_MIN, layout::SIDEBAR_MAX);
        }
        self.panels = panels;
        let (sidebar_w, detail_w) = (panels.sidebar, panels.detail);
        div()
            .size_full()
            .flex()
            .flex_col()
            .on_drag_move::<SplitDrag>(cx.listener(|this, e, _, cx| this.on_split_move(e, cx)))
            .on_drop::<SplitDrag>(cx.listener(|this, _, _, cx| this.end_split(cx)))
            .child(self.render_banners(cx))
            .children(self.render_view_banner(cx))
            .child(self.render_history_banners(cx))
            .children(self.render_bisect_banner(cx))
            .children(self.render_lfs_banner(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.render_sidebar(cx))
                    .when(!panels.folded, |d| {
                        d.child(self.splitter(
                            "split-sidebar",
                            layout::Edge::Sidebar,
                            sidebar_w,
                            cx,
                        ))
                    })
                    .child(if self.editor.is_some() {
                        self.render_editor(cx)
                    } else if self.rebase.is_some() {
                        self.render_rebase(cx)
                    } else if self.conflict.is_some() {
                        self.render_conflict(cx)
                    } else if self.explore.is_some() {
                        self.render_explore(cx)
                    } else if self.diff_open.is_some() {
                        self.render_diff(cx).into_any_element()
                    } else if self.pr_view.is_some() {
                        self.render_pr(cx)
                    } else if self
                        .repo
                        .as_ref()
                        .is_some_and(|s| s.status.is_none() && s.commits.is_empty())
                    {
                        // Only before anything is read: a worktree switch keeps the graph on
                        // screen while the new folder's status is read.
                        crate::ui::pattern::waiting(s::OPENING_REPO, cx).into_any_element()
                    } else {
                        self.render_graph(window, cx).into_any_element()
                    })
                    .child(self.splitter("split-detail", layout::Edge::Detail, detail_w, cx))
                    .child(self.render_detail(cx)),
            )
            .relative()
            .children(self.render_progress_toast(cx))
    }

    /// The column headers over the graph: right-click picks the columns, the edges between
    /// headers drag to resize (both remembered).
    fn render_graph_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let prefs = self.layout_prefs(cx);
        let title = |c: GraphColumn| match c {
            GraphColumn::Refs => s::COL_REFS,
            GraphColumn::Graph => s::COL_GRAPH,
            GraphColumn::Message => s::COL_MESSAGE,
            GraphColumn::Author => s::COL_AUTHOR,
            GraphColumn::Date => s::COL_DATE,
            GraphColumn::Sha => s::COL_SHA,
        };
        let cell = |c: GraphColumn| {
            clip(SharedString::from(format!("col-{c:?}")), title(c))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
        };
        let mut row = div()
            .id("graph-header")
            .flex_none()
            .w_full()
            .map(crate::ui::size::header_row)
            .flex()
            .items_center()
            .gap_2()
            .pr_3()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .overflow_hidden();
        for c in self.graph_cols.clone() {
            let resizable = c != GraphColumn::Message;
            let width = match c {
                GraphColumn::Refs => prefs.refs_width,
                GraphColumn::Graph => self.graph_width,
                GraphColumn::Author => prefs.author_width,
                GraphColumn::Date => prefs.date_width,
                GraphColumn::Sha => prefs.sha_width,
                GraphColumn::Message => 0.,
            };
            let inner = if c == GraphColumn::Graph
                && (self.graph_mode == layout::GraphMode::Narrow || width < layout::GRAPH_TITLE_MIN)
            {
                div()
                    .id("col-graph-compact")
                    .flex_none()
                    .w(px(width - layout::SPLITTER))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        crate::ui::icons::inline(crate::ui::icons::GRAPH)
                            .text_color(theme.muted_foreground),
                    )
                    .tooltip(crate::ui::menus::tip(s::COL_GRAPH_COMPACT))
                    .into_any_element()
            } else if c == GraphColumn::Message {
                div()
                    .flex_1()
                    .min_w(px(layout::MESSAGE_MIN / 2.))
                    .h_full()
                    .flex()
                    .items_center()
                    .child(cell(c).flex_1())
                    .into_any_element()
            } else {
                // A resizable column's splitter sits beside its title, inside the same width, so
                // the title can never push it out of reach.
                let title_w = if resizable {
                    width - layout::SPLITTER
                } else {
                    width
                };
                div()
                    .flex_none()
                    .w(px(title_w))
                    .h_full()
                    .flex()
                    .items_center()
                    .pl_1()
                    .overflow_hidden()
                    .child(cell(c).flex_1().min_w_0())
                    .into_any_element()
            };
            if resizable {
                row = row.child(div().flex_none().h_full().flex().child(inner).child(
                    self.splitter(
                        SharedString::from(format!("col-split-{c:?}")),
                        layout::Edge::Column(c),
                        width,
                        cx,
                    ),
                ));
            } else {
                row = row.child(inner);
            }
        }
        let weak = cx.entity().downgrade();
        let hidden = prefs.hidden_columns.clone();
        row.context_menu(crate::ui::menus::full(move |mut menu, _, _| {
            menu = menu.label(s::COLUMNS_MENU);
            for c in GraphColumn::ALL {
                if c == GraphColumn::Message {
                    continue;
                }
                let shown = !hidden.contains(&c);
                let weak = weak.clone();
                menu = menu.item(PopupMenuItem::new(title(c)).checked(shown).on_click(
                    move |_, _, cx| {
                        let _ = weak.update(cx, |_, cx| {
                            app_state::update_settings(cx, |s| {
                                let h = &mut s.layout.hidden_columns;
                                if shown {
                                    h.push(c);
                                } else {
                                    h.retain(|x| *x != c);
                                }
                            })
                        });
                    },
                ));
            }
            menu
        }))
        .into_any_element()
    }

    fn render_graph(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        // Which columns fit: the centre's width is the window's less both side panels.
        let centre = crate::ui::zoom::unzoom(window.viewport_size().width)
            - self.panels.sidebar
            - self.panels.detail
            - layout::SPLITTER * 2.
            - 24.;
        let lanes = self
            .repo
            .as_ref()
            .map_or(1, |s| s.rows.iter().map(|r| r.width).max().unwrap_or(1));
        let prefs = self.layout_prefs(cx);
        (self.graph_width, self.graph_mode) = layout::graph_column(
            graph_view::cell_width(lanes.min(10)),
            graph_view::cell_width(2),
            prefs.graph_width,
        );
        self.graph_cols = layout::fit_columns(&prefs);
        let table_w = layout::table_width(centre, &self.graph_cols, self.graph_width, &prefs);
        let header = self.render_graph_header(cx);
        let state = self.repo.as_ref().expect("repo open");
        // While the work-in-progress row is hidden the list starts at the first commit.
        let skip = state.wip_offset();
        let count = state.row_count() - skip;
        let footer = if state.loading_page {
            Some(s::LOADING_MORE)
        } else if state.commits.is_empty() && state.status.is_some() {
            Some(s::NO_COMMITS)
        } else if state.status.is_none() {
            Some(s::LOADING)
        } else {
            None
        };
        let error = state.error.clone();
        // While the cache is being written, or just after, a quiet line; the suggestion with its
        // copy button only when the automatic write is off, not allowed here or failed.
        let quiet = match &state.speedup {
            Speedup::Running => Some((s::SPEEDING_UP, theme.muted_foreground)),
            Speedup::Done => Some((s::SPED_UP, theme.green)),
            _ => None,
        };
        let failed = match &state.speedup {
            Speedup::Failed(e) => Some(e.clone()),
            _ => None,
        };
        let suggest = state.suggest_commit_graph
            && matches!(
                state.speedup,
                Speedup::Idle | Speedup::Skipped | Speedup::Failed(_)
            )
            && (failed.is_some()
                || state.speedup == Speedup::Skipped
                || !app_state::settings(cx).auto_commit_graph);
        let graph_bar = self.render_graph_bar(cx);
        let search_bar = self.render_search_bar(cx);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .key_context("Graph")
            .track_focus(&self.graph_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| window_focus(w, &this.graph_focus, cx)),
            )
            .on_action(cx.listener(Self::on_next))
            .on_action(cx.listener(Self::on_prev))
            .child(graph_bar)
            .children(search_bar)
            .when_some(error, |d, e| {
                d.child(crate::ui::pattern::banner(crate::ui::pattern::Tone::Danger, cx).child(e))
            })
            .when_some(quiet, |d, (text, color)| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_1()
                        .text_xs()
                        .text_color(color)
                        .child(crate::ui::icons::inline(crate::ui::icons::QUICK).text_color(color))
                        .child(div().flex_1().min_w_0().child(text)),
                )
            })
            .when(suggest, |d| {
                d.child(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Warning, cx)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(s::SLOW_GRAPH)
                                .when_some(failed, |d, e| {
                                    d.child(div().text_xs().text_color(theme.danger).child(e))
                                }),
                        )
                        .when(state.speedup != Speedup::Skipped, |d| {
                            d.child(crate::ui::toolbar::pointer(
                                crate::ui::button::secondary(
                                    "speed-up",
                                    crate::ui::button::Size::Regular,
                                )
                                .label(s::SPEED_UP)
                                .tooltip(s::SPEED_UP_TIP)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(state) = this.repo.as_mut() {
                                        state.speedup = Speedup::Running;
                                    }
                                    this.speed_up_history(cx);
                                })),
                                true,
                            ))
                        }),
                )
            })
            // The header and rows scroll sideways together when the columns need more room than
            // there is; the vertical scrollbar stays at the visible right edge.
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("graph-h")
                            .size_full()
                            .overflow_x_scroll()
                            .track_scroll(&self.graph_h)
                            .child(
                                div()
                                    .w(px(table_w))
                                    .h_full()
                                    .flex()
                                    .flex_col()
                                    .child(header)
                                    .child(
                div()
                    .id("graph-scroll")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(|this, e: &MouseDownEvent, _, cx| {
                            if this.autoscroll.is_some() {
                                this.stop_autoscroll(cx);
                            } else {
                                this.start_autoscroll(e.position, cx);
                            }
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        uniform_list(
                            "graph",
                            count,
                            cx.processor(
                                move |this, range: std::ops::Range<usize>, _window, cx| {
                                    let range = range.start + skip..range.end + skip;
                                    let near_end = this
                                        .repo
                                        .as_ref()
                                        .is_some_and(|s| s.wants_page(range.end));
                                    if near_end {
                                        this.load_more(cx);
                                    }
                                    let wanted: Vec<(String, String)> = this
                                        .repo
                                        .as_ref()
                                        .map(|s| {
                                            let end = range.end.min(s.commits.len() + 1);
                                            (range.start.max(1)..end)
                                                .map(|ix| &s.commits[ix - 1])
                                                .map(|c| (c.author_email.clone(), c.id.clone()))
                                                .collect()
                                        })
                                        .unwrap_or_default();
                                    this.request_avatars(wanted, cx);
                                    range
                                        .map(|ix| this.render_graph_row(ix, cx))
                                        .collect::<Vec<_>>()
                                },
                            ),
                        )
                        .track_scroll(&self.graph_scroll)
                        .size_full(),
                    ),
                                    ),
                            ),
                    )
                    // A soft shade on an edge while columns are hidden past it.
                    .map(|d| {
                        let off = -f32::from(self.graph_h.offset().x);
                        let max = f32::from(self.graph_h.max_offset().x);
                        d.children(crate::ui::edges::shades(off > 0.5, off < max - 0.5, &theme))
                    })
                    .horizontal_scrollbar(&self.graph_h)
                    .vertical_scrollbar(&self.graph_scroll),
            )
            .when_some(footer, |d, f| {
                d.child(if f == s::NO_COMMITS {
                    crate::ui::pattern::empty(f, cx)
                } else {
                    crate::ui::pattern::loading(f, cx)
                })
            })
    }

    fn render_graph_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = &cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        if state.is_placeholder(ix) {
            // Counted but not read yet: an empty row of the same height until its page arrives.
            return div()
                .id(("row", ix))
                .h(px(row_height(theme)))
                .into_any_element();
        }
        let selected = match state.selection {
            Selection::WorkingTree => ix == 0,
            Selection::Commit(i) => ix == i + 1,
        };
        let marked =
            ix > 0 && self.marked.len() > 1 && self.marked.contains(&state.commits[ix - 1].id);
        let (hit, current_hit) = if ix > 0 {
            self.search_hit(&state.commits[ix - 1].id)
        } else {
            (false, false)
        };
        // While a search has matches, every other row (the work-in-progress row too) is dimmed.
        let dimmed = !selected && self.search_has_matches() && !hit;
        let bisect_tint = if ix > 0 {
            self.bisect_tint(&state.commits[ix - 1].id, cx)
        } else {
            None
        };
        // The row's lane colour; the work-in-progress row takes the checked-out branch's.
        let lane = graph_view::lane_color(
            &graph_view::lane_palette(theme),
            if ix > 0 {
                state.rows[ix - 1].color
            } else {
                state.head_lane_color().unwrap_or(0)
            },
        );
        let base = div()
            .id(("row", ix))
            // N2b: a branch label dropped here offers merge, rebase or cherry-pick.
            .when(ix > 0, |d| {
                d.drag_over::<drop::DraggedRef>(|st, _, _, cx| st.bg(cx.theme().drop_target))
                    .on_drop(cx.listener(move |this, d: &drop::DraggedRef, w, cx| {
                        this.on_ref_drop(d, ix, w, cx)
                    }))
            })
            .w_full()
            .h(px(row_height(theme)))
            .flex()
            .items_center()
            .gap_2()
            .pr_3()
            .cursor_pointer()
            // The selected row takes its branch's own colour at full strength, well above the
            // greyed tint of the others (maintainer, 2026-12-18).
            .when(selected, |d| d.child(row_band(lane.opacity(SELECTED_TINT))))
            .when(!selected && marked, |d| {
                d.bg(theme.list_active.opacity(0.6))
            })
            .when(!selected && self.menu_row == Some(ix), |d| {
                d.bg(theme.list_active.opacity(0.6))
            })
            .when(!selected && !marked && hit, |d| {
                d.bg(theme.warning.opacity(if current_hit { 0.35 } else { 0.14 }))
            })
            // The match mark is drawn over the row's edge so it never shifts the graph sideways.
            .relative()
            .when(hit, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(px(2.))
                        .bg(theme.warning),
                )
            })
            // The selected row also carries a bar on its left edge in the accent colour, so it
            // stands out among tinted branch tips (reported 2026-12-17).
            .when(selected, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(px(crate::ui::layout::SELECTED_BAR))
                        .bg(lane),
                )
            })
            // N2h: the commit being tested and the marked ends while bisecting.
            .when_some(bisect_tint.filter(|_| !selected), |d, c| d.bg(c))
            .when(!selected && !marked && !hit, |d| {
                d.hover(|s| s.bg(theme.list_hover))
            })
            .when(dimmed, |d| d.opacity(SEARCH_DIM))
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                let selection = if ix == 0 {
                    Selection::WorkingTree
                } else {
                    Selection::Commit(ix - 1)
                };
                let m = ev.modifiers();
                this.mark(ix, m.secondary(cx), m.shift);
                this.select(selection, cx);
            }));
        if ix == 0 {
            let base = base.when(!selected && !marked && !hit, |d| {
                d.child(row_band(lane_tint(lane)))
            });
            return self.render_wip_row(base, cx);
        }
        let commit = &state.commits[ix - 1];
        let row = state.rows[ix - 1].clone();
        let labels = state
            .refs_by_target
            .get(&commit.id)
            .map(|refs| {
                let mut labels = ref_labels::labels_for(
                    refs,
                    &state.remotes,
                    state.default_remote().as_deref(),
                    state.remote_tags.as_ref(),
                );
                let linked = self.is_linked_worktree();
                let placed: Vec<_> = state
                    .worktrees
                    .iter()
                    .filter(|w| w.head.as_deref() == Some(commit.id.as_str()))
                    .filter_map(|w| {
                        let here = crate::git::worktree::same_path(&w.path, &state.repo.root);
                        // The main checkout open here is the plain local label.
                        (!here || linked).then(|| ref_labels::PlacedWorktree {
                            name: w.name(),
                            path: w.path.display().to_string(),
                            branch: w.branch.as_deref(),
                            changes: state.worktree_changes.get(&w.path).copied().unwrap_or(0),
                            here,
                        })
                    })
                    .collect();
                ref_labels::place_worktrees(&mut labels, &placed, &commit.id);
                labels
            })
            .unwrap_or_default();
        // A detached HEAD (as during a rebase) has no branch label: show where it is.
        let labels = match state.status.as_ref().map(|s| &s.branch) {
            Some(b) if b.head.is_none() && b.oid.as_deref() == Some(commit.id.as_str()) => {
                let mut all = vec![ref_labels::head_label(&commit.id)];
                all.extend(labels);
                all
            }
            _ => labels,
        };
        let now = time::now();
        let face = avatar_face(
            self.avatars.get(&commit.author_email),
            &commit.author_name,
            px(graph_view::FACE),
            theme,
        );
        let state = self.repo.as_ref().expect("repo open");
        let stash = state.stashes.iter().find(|s| s.id == commit.id);
        let menu: MenuBuilder = match stash {
            Some(st) => Box::new(branches::ref_menu(
                cx.entity().downgrade(),
                crate::git::refs::stash_ref(st),
            )),
            None => Box::new(commit_menu(
                cx.entity().downgrade(),
                commit.id.clone(),
                commit.subject.clone(),
                state.status.as_ref().and_then(|s| s.branch.oid.as_deref()) == Some(&commit.id),
                commit.parents.is_empty(),
                if self.marked.contains(&commit.id) {
                    self.marked.len()
                } else {
                    0
                },
                state.github_repo.clone(),
            )),
        };
        let prefs = self.layout_prefs(cx);
        // Every row carries a faint tint of its lane's colour (the maintainer's reference,
        // 2026-12-17), so a branch reads as one band down the graph; the same for tips and
        // other commits, well below the selection's so the selected row stands out.
        let on_head =
            state.status.as_ref().and_then(|s| s.branch.oid.as_deref()) == Some(commit.id.as_str());
        let base = base.when(!selected && !marked && !hit, |d| {
            d.child(row_band(if on_head {
                lane.opacity(HEAD_TINT)
            } else {
                lane_tint(lane)
            }))
        });
        let mut out = base;
        let mut face = Some(face);
        for col in self.graph_cols.clone() {
            out = match col {
                GraphColumn::Refs => {
                    out.child(self.render_refs_cell(ix, &labels, prefs.refs_width, lane, cx))
                }
                GraphColumn::Graph => out.child(
                    div()
                        .relative()
                        .flex_none()
                        .w(px(self.graph_width))
                        .h_full()
                        .overflow_hidden()
                        .child(graph_cell(
                            row.clone(),
                            &graph_view::lane_palette(theme),
                            theme,
                            face.take().unwrap_or_else(|| div().into_any_element()),
                            self.graph_mode,
                            self.graph_width,
                            self.wip_line(ix - 1, theme),
                        ))
                        // Clipped lanes fade into a shade at the column's right edge.
                        .children(crate::ui::edges::shades(
                            false,
                            self.graph_mode == layout::GraphMode::Clipped,
                            theme,
                        )),
                ),
                // A thin rule in the commit's lane colour at the message's left edge.
                GraphColumn::Message => out.child(
                    div()
                        .flex()
                        .items_center()
                        .flex_1()
                        .min_w(px(layout::MESSAGE_MIN / 2.))
                        .border_l_2()
                        .border_color(lane)
                        .pl_2()
                        .children(self.row_marks(ix, &commit.id, &labels, cx))
                        .child(clip(("subject", ix), commit.subject.clone()).flex_1()),
                ),
                GraphColumn::Author => out.child(
                    clip(("author", ix), commit.author_name.clone())
                        .flex_none()
                        .w(px(prefs.author_width))
                        .text_color(theme.muted_foreground),
                ),
                GraphColumn::Date => out.child(
                    clip(("date", ix), time::relative(commit.author_time, now))
                        .flex_none()
                        .w(px(prefs.date_width))
                        .text_color(theme.muted_foreground),
                ),
                GraphColumn::Sha => out.child(
                    div()
                        .flex_none()
                        .overflow_hidden()
                        .w(px(prefs.sha_width))
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(commit.id[..8].to_string()),
                ),
            };
        }
        // The row stays marked while its right-click menu is open (cleared when the menu goes).
        let weak = cx.entity().downgrade();
        out.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _, _, cx| {
                this.menu_row = Some(ix);
                cx.notify();
            }),
        )
        .context_menu(crate::ui::menus::full(move |m, window, mcx| {
            let weak = weak.clone();
            mcx.subscribe_self(move |_, _: &DismissEvent, cx| {
                let _ = weak.update(cx, |t, cx| {
                    if t.menu_row == Some(ix) {
                        t.menu_row = None;
                        cx.notify();
                    }
                });
            })
            .detach();
            menu(m, window, mcx)
        }))
        .into_any_element()
    }

    /// The dotted line from the work-in-progress row to the checked-out commit, as it passes
    /// commit `i`: through every row above that commit, ending at its dot.
    fn wip_line(
        &self,
        i: usize,
        theme: &gpui_kit::component::Theme,
    ) -> Option<graph_view::WipLine> {
        let state = self.repo.as_ref()?;
        if state.wip_hidden() {
            return None;
        }
        let head = state.status.as_ref()?.branch.oid.as_deref()?;
        let h = state.commits.iter().position(|c| c.id == head)?;
        if i > h {
            return None;
        }
        let row = &state.rows[h];
        Some(graph_view::WipLine {
            column: row.column,
            color: graph_view::lane_color(&graph_view::lane_palette(theme), row.color),
            ends_here: i == h,
        })
    }

    /// The work-in-progress row laid out in the graph's columns: nothing under the labels, a
    /// dashed ring in the checked-out branch's lane, and what is in flight under the message.
    fn render_wip_row(&self, base: Stateful<Div>, cx: &mut Context<Self>) -> AnyElement {
        let theme = &cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let prefs = self.layout_prefs(cx);
        let head = state.status.as_ref().and_then(|s| s.branch.oid.clone());
        let (column, color) = head
            .and_then(|id| state.commits.iter().position(|c| c.id == id))
            .map_or((0, theme.muted_foreground), |i| {
                let row = &state.rows[i];
                (
                    row.column,
                    graph_view::lane_color(&graph_view::lane_palette(theme), row.color),
                )
            });
        let content = self.wip_row_content(cx);
        let mut content = Some(content);
        let mut out = base;
        for col in self.graph_cols.clone() {
            let width = match col {
                GraphColumn::Refs => prefs.refs_width,
                GraphColumn::Author => prefs.author_width,
                GraphColumn::Date => prefs.date_width,
                GraphColumn::Sha => prefs.sha_width,
                GraphColumn::Graph | GraphColumn::Message => 0.,
            };
            out = match col {
                GraphColumn::Graph => out.child(
                    div()
                        .flex_none()
                        .w(px(self.graph_width))
                        .h_full()
                        .overflow_hidden()
                        .child(graph_view::wip_cell(
                            column,
                            color,
                            theme,
                            self.graph_mode,
                            self.graph_width,
                        )),
                ),
                GraphColumn::Message => out.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_1()
                        .min_w(px(layout::MESSAGE_MIN / 2.))
                        .pl_2()
                        .children(content.take().unwrap_or_default()),
                ),
                _ => out.child(div().flex_none().w(px(width))),
            };
        }
        out.into_any_element()
    }

    /// The refs column: the most relevant label and "+N", tinted with the commit's lane colour.
    /// Hovering opens one panel just below the cell listing the other refs (the full first one
    /// when it is the only label), drawn above the rows under it; the row itself does not move.
    /// Click selects, double-click checks out, right-click opens the ref's menu.
    fn render_refs_cell(
        &self,
        ix: usize,
        labels: &[Label],
        width: f32,
        lane: Hsla,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let expanded = self.hovered_refs == Some(ix) && !labels.is_empty();
        let pics = self.remote_pics();
        let mut cell = div()
            .id(("refs", ix))
            .relative()
            .flex_none()
            .w(px(width))
            .h_full()
            .flex()
            .items_center()
            .gap_1()
            .pl_1()
            .overflow_hidden();
        let badge = self.pr_badge(ix, labels, cx);
        // A pull request badge takes room from the first label, which clips.
        let room = if badge.is_some() { 96. } else { 36. };
        if let Some(first) = labels.first() {
            cell = cell
                .child(label_chip_plain(
                    ("ref-first", ix),
                    first,
                    &theme,
                    &pics,
                    px((width - room).max(40.)),
                    Some(lane),
                ))
                .when(labels.len() > 1, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!("+{}", labels.len() - 1)),
                    )
                })
                // Only entering expands; leaving is seen by the expansion, which covers the cell.
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered && this.hovered_refs != Some(ix) {
                        this.hovered_refs = Some(ix);
                        cx.notify();
                    }
                }));
        }
        // N2b: the row's first local branch can be dragged onto another row.
        let cell = match Self::draggable_ref(labels) {
            Some(r) => cell.on_drag(r, |d, _, _, cx| cx.new(|_| d.clone())),
            None => cell,
        };
        let cell = cell.children(badge);
        if !expanded {
            return cell.into_any_element();
        }
        let weak = cx.entity().downgrade();
        // Maintainer, 2026-12-15: the other labels stack BELOW the cell in one clean panel
        // (popover background, one border, aligned), drawn above the rows under it. A clear
        // cover over the cell keeps the pointer "inside" while it moves down into the panel, and
        // acts as the cell itself: click selects, double-click checks out the first label.
        let row_h = row_height(&theme);
        // Every label, the first included: the cell clips its name, the panel shows it whole.
        let listed: Vec<&Label> = labels.iter().collect();
        // Full names in the panel: it floats over the next columns, so it is not held to the cell.
        let chip_max = px(480.);
        let items = listed.into_iter().enumerate().map(|(i, l)| {
            let r = l.r#ref.clone();
            let acts = l.acts();
            let item = div()
                .id(SharedString::from(format!("ref-item-{ix}-{i}")))
                .flex()
                .items_center()
                .px_1()
                .py_1()
                .radius_row()
                .cursor_pointer()
                .hover(|d| d.bg(theme.list_hover))
                .child(
                    label_chip_plain(
                        SharedString::from(format!("ref-chip-{ix}-{i}")),
                        l,
                        &theme,
                        &pics,
                        chip_max,
                        None,
                    )
                    // The panel carries the one border; each label keeps only its colour wash.
                    .border_0(),
                )
                .on_click(cx.listener({
                    let r = r.clone();
                    move |this, e: &ClickEvent, w, cx| {
                        cx.stop_propagation();
                        if e.click_count() == 2 && acts {
                            this.activate_ref(r.clone(), w, cx);
                        } else {
                            this.select(Selection::Commit(ix - 1), cx);
                        }
                    }
                }));
            if acts {
                item.context_menu(crate::ui::menus::full(branches::ref_menu(weak.clone(), r)))
                    .into_any_element()
            } else {
                item.into_any_element()
            }
        });
        // The first label a checkout or menu can act on (a detached HEAD's label cannot).
        let Some(first) = labels.iter().find(|l| l.acts()).map(|l| l.r#ref.clone()) else {
            return cell.into_any_element();
        };
        let cover = div()
            .id(("refs-cover", ix))
            .w(px(width))
            .h(px(row_h))
            .cursor_pointer()
            .on_click(cx.listener({
                let r = first.clone();
                move |this, e: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    if e.click_count() == 2 {
                        this.activate_ref(r.clone(), w, cx);
                    } else {
                        this.select(Selection::Commit(ix - 1), cx);
                    }
                }
            }))
            .context_menu(crate::ui::menus::full(branches::ref_menu(
                weak.clone(),
                first,
            )));
        let panel = div()
            .id(("refs-panel", ix))
            .min_w(px(width))
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .shadow_lg()
            .children(items);
        let expansion = div()
            .id(("refs-pop", ix))
            .absolute()
            .top_0()
            .left_0()
            .flex()
            .flex_col()
            .on_hover(cx.listener(|this, hovered: &bool, window, cx| {
                if *hovered {
                    this.refs_held = false;
                } else if crate::ui::menus::any_open(window, cx) {
                    // The menu opened over the labels covers the pointer: collapsing now would
                    // drop the element that owns the menu, and the menu with it.
                    this.refs_held = true;
                } else {
                    this.hovered_refs = None;
                    cx.notify();
                }
            }))
            .child(cover)
            .child(panel);
        cell.child(deferred(expansion).with_priority(1))
            .into_any_element()
    }

    fn render_diff(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let source = self.diff_open.clone().expect("diff open");
        let split = self.diff_split;
        let ws = self.diff_ws();
        // A submodule's summary sits above its diff; an LFS file's view replaces the pointer text.
        let (extra, hide_text) = match self.render_diff_extra(cx) {
            Some((e, hide)) => (Some(e), hide),
            None => (None, false),
        };
        let label = match &source {
            PatchSource::Commit { file, .. }
            | PatchSource::Range { file, .. }
            | PatchSource::Between { file, .. } => file.path.clone(),
            PatchSource::Compare { file, .. } => format!("{} ({})", file.path, s::VS_WORKTREE),
            PatchSource::Staged { path } => format!("{path} ({})", s::STAGED),
            PatchSource::Unstaged { path } | PatchSource::Untracked { path } => {
                format!("{path} ({})", s::UNSTAGED)
            }
            PatchSource::Blob { rev, path } => format!("{path} ({})", &rev[..rev.len().min(8)]),
        };
        let words = self.diff_words;
        let whole = self.whole_file;
        let find_bar = self.render_diff_find(cx);
        div()
            .id("diff-pane")
            .key_context("Diff")
            .track_focus(&self.diff_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| window_focus(w, &this.diff_focus, cx)),
            )
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .map(crate::ui::size::pane_header)
                    .overflow_hidden()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(clip("diff-path", label).flex_1().min_w(px(48.)))
                    // On a narrow pane the buttons scroll sideways (shaded at a hidden edge) and
                    // Close stays in reach; they used to run past the pane's edge, Close with them.
                    .child(
                        div()
                            .relative()
                            .flex_shrink(1.)
                            .min_w_0()
                            .child(
                                div()
                                    .id("diff-head-tools")
                                    .overflow_x_scroll()
                                    .track_scroll(&self.diff_head_h)
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child({
                                        let weak = cx.entity().downgrade();
                                        crate::ui::button::icon_segmented(
                                            "diff-mode",
                                            vec![
                                                IconSegment {
                                                    icon: icons::DIFF_UNIFIED,
                                                    tip: s::DIFF_UNIFIED_TIP.into(),
                                                    chosen: !split,
                                                },
                                                IconSegment {
                                                    icon: icons::DIFF_SPLIT,
                                                    tip: s::DIFF_SPLIT_TIP.into(),
                                                    chosen: split,
                                                },
                                            ],
                                            move |i, _, cx| {
                                                let _ = weak.update(cx, |this, cx| {
                                                    this.set_diff_split(i == 1, cx)
                                                });
                                            },
                                            theme.border,
                                        )
                                    })
                                    .child({
                                        let weak = cx.entity().downgrade();
                                        let units = [Some(Unit::Words), Some(Unit::Letters), None];
                                        crate::ui::button::icon_segmented(
                                            "diff-words",
                                            vec![
                                                IconSegment {
                                                    icon: icons::HIGHLIGHT_WORDS,
                                                    tip: s::HIGHLIGHT_WORDS_TIP.into(),
                                                    chosen: words == units[0],
                                                },
                                                IconSegment {
                                                    icon: icons::HIGHLIGHT_LETTERS,
                                                    tip: s::HIGHLIGHT_LETTERS_TIP.into(),
                                                    chosen: words == units[1],
                                                },
                                                IconSegment {
                                                    icon: icons::HIGHLIGHT_LINES,
                                                    tip: s::HIGHLIGHT_LINES_TIP.into(),
                                                    chosen: words == units[2],
                                                },
                                            ],
                                            move |i, _, cx| {
                                                let _ = weak.update(cx, |this, cx| {
                                                    this.set_word_highlight(units[i], cx)
                                                });
                                            },
                                            theme.border,
                                        )
                                    })
                                    .child(crate::ui::toolbar::pointer(
                                        crate::ui::button::icon(
                                            "diff-ws",
                                            icons::IGNORE_WHITESPACE,
                                            s::IGNORE_WHITESPACE_NAMED_TIP,
                                            ws.all,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_ignore_whitespace(cx)
                                        })),
                                        true,
                                    ))
                                    .child({
                                        let weak = cx.entity().downgrade();
                                        crate::ui::toolbar::pointer(
                                            crate::ui::button::icon(
                                                "diff-ws-more",
                                                icons::WHITESPACE_MORE,
                                                s::WHITESPACE_MORE_TIP,
                                                ws.space_change || ws.blank_lines || ws.cr_at_eol,
                                            )
                                            .dropdown_menu(crate::ui::menus::full(
                                                move |menu: PopupMenu, _, _| {
                                                    let item = |label: &'static str,
                                                                on: bool,
                                                                f: fn(&mut crate::git::diff::Whitespace, bool)| {
                                                        let weak = weak.clone();
                                                        PopupMenuItem::new(label).checked(on).on_click(
                                                            move |_, _, cx| {
                                                                let _ = weak.update(cx, |this, cx| {
                                                                    this.set_diff_ws(move |w| f(w, !on), cx)
                                                                });
                                                            },
                                                        )
                                                    };
                                                    menu.item(item(s::IGNORE_SPACE_CHANGE, ws.space_change, |w, v| w.space_change = v))
                                                        .item(item(s::IGNORE_BLANK_LINES, ws.blank_lines, |w, v| w.blank_lines = v))
                                                        .item(item(s::IGNORE_CR_AT_EOL, ws.cr_at_eol, |w, v| w.cr_at_eol = v))
                                                },
                                            )),
                                            true,
                                        )
                                    })
                                    .when(
                                        crate::app::file_preview::text::text_kind(source.path())
                                            .is_some(),
                                        |d| {
                                            let on = self.diff_rendered;
                                            d.child(crate::ui::toolbar::pointer(
                                                crate::ui::button::icon(
                                                    "diff-rendered",
                                                    icons::VIEW,
                                                    if on {
                                                        s::DIFF_SHOW_CHANGES_TIP
                                                    } else {
                                                        s::DIFF_RENDERED_TIP
                                                    },
                                                    on,
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.toggle_rendered(cx)
                                                })),
                                                true,
                                            ))
                                        },
                                    )
                                    .child(crate::ui::toolbar::pointer(
                                        crate::ui::button::icon(
                                            "diff-whole",
                                            icons::WHOLE_FILE,
                                            if whole {
                                                s::DIFF_CHANGES_ONLY_TIP
                                            } else {
                                                s::DIFF_WHOLE_FILE_TIP
                                            },
                                            whole,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.toggle_whole_file(cx)
                                            }),
                                        ),
                                        true,
                                    ))
                                    .when(!matches!(source, PatchSource::Blob { .. }), |d| {
                                        let path = source.path().to_string();
                                        d.child(crate::ui::toolbar::pointer(
                                            crate::ui::button::icon(
                                                "diff-edit",
                                                icons::EDIT,
                                                s::EDIT_FILE_TIP,
                                                false,
                                            )
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                this.edit_file(path.clone(), w, cx)
                                            })),
                                            true,
                                        ))
                                    })
                                    .child(crate::ui::toolbar::pointer(
                                        crate::ui::button::icon(
                                            "diff-find",
                                            icons::FIND,
                                            s::CMD_FIND_IN_DIFF,
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, w, cx| {
                                                this.open_diff_find(w, cx)
                                            }),
                                        ),
                                        true,
                                    )),
                            )
                            .children({
                                let off = -f32::from(self.diff_head_h.offset().x);
                                let max = f32::from(self.diff_head_h.max_offset().x);
                                crate::ui::edges::shades(off > 0.5, off < max - 0.5, &theme)
                            }),
                    )
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::icon("diff-close", icons::CLOSE, s::DIFF_CLOSE_TIP, false)
                        .on_click(cx.listener(|this, _, _, cx| this.close_diff(cx))),
                        true,
                    )),
            )
            .children(find_bar)
            .children(self.render_hunk_bar(cx))
            .children(extra.map(|e| {
                // The preview keeps its own height and scrolls: in a flex column it was squeezed
                // by the diff text below it, and its pictures spilled over the slider. With the
                // text hidden it fills the pane; with text it stops at a share of the pane.
                div()
                    .relative()
                    .min_h_0()
                    .map(|d| if hide_text { d.flex_1() } else { d.flex_none().max_h(relative(0.6)) })
                    .child(
                        div()
                            .id("diff-extra")
                            .size_full()
                            .track_scroll(&self.diff_extra_scroll)
                            .overflow_y_scroll()
                            .child(e),
                    )
                    .vertical_scrollbar(&self.diff_extra_scroll)
            }))
            .when(!hide_text || self.diff_error.is_some(), |d| d.child({
                let rows = if let Some(r) = self.render_rendered(cx) {
                    Some(r)
                } else if self.diff_error.is_none() && !hide_text {
                    self.render_diff_rows(cx)
                } else {
                    None
                };
                div().flex_1().min_h_0().child(match (&self.diff_error, rows) {
                    (Some(e), _) => crate::ui::pattern::error(e.clone(), cx).into_any_element(),
                    (None, Some(rows)) => rows,
                    (None, None) if self.diff_loading => {
                        crate::ui::pattern::loading(s::LOADING, cx).into_any_element()
                    }
                    (None, None) => div()
                        .p_3()
                        .text_color(theme.muted_foreground)
                        .when(!hide_text, |d| d.child(s::NO_DIFF))
                        .into_any_element(),
                })
            }))
    }

    /// A clickable file list, as paths or as a folder tree. Each entry: (badge, path, source).
    fn file_rows(
        &self,
        id: &'static str,
        kind: ListKind,
        entries: Vec<(String, String, PatchSource)>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let open = self.diff_open.clone();
        let hovered = self.hovered_row;
        let row = |key: usize,
                   depth: usize,
                   badge: String,
                   label: String,
                   source: PatchSource,
                   cx: &mut Context<Self>| {
            let active = open.as_ref() == Some(&source);
            let path = source.path().to_string();
            let action = if hovered == Some((id, key)) {
                self.row_action(kind, path.clone(), key, cx)
            } else {
                None
            };
            let path_for_marks = path.clone();
            let menu = self.file_menu(kind, path, cx);
            div()
                .id((id, key))
                .flex()
                .items_center()
                .gap_2()
                .px_1()
                .pl(px(4. + depth as f32 * 14.))
                .radius_row()
                .cursor_pointer()
                .when(active, |d| d.bg(theme.list_active))
                .when(!active, |d| d.hover(|s| s.bg(theme.list_hover)))
                .child(super::status::mark(&badge, &theme))
                .child(clip(SharedString::from(format!("{id}-label-{key}")), label).flex_1())
                .children(self.lfs_marks(&path_for_marks, key, cx))
                .children(action)
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if *over {
                        this.hovered_row = Some((id, key));
                    } else if this.hovered_row == Some((id, key)) {
                        this.hovered_row = None;
                    }
                    cx.notify();
                }))
                .on_click(
                    cx.listener(move |this, _, window, cx| match (&source, kind) {
                        (PatchSource::Unstaged { path }, ListKind::Conflicted) => {
                            this.open_conflict(path.clone(), window, cx)
                        }
                        _ => this.open_diff(source.clone(), cx),
                    }),
                )
                .context_menu(crate::ui::menus::full(menu))
                .into_any_element()
        };
        if !self.tree_view && id != "afile" {
            return entries
                .into_iter()
                .enumerate()
                .map(|(i, (b, p, src))| row(i, 0, b, p, src, cx))
                .collect();
        }
        let rows = file_tree::build(entries.iter().map(|(_, p, _)| p.as_str()));
        let active = open.as_ref().map(|s| format!("{}/", s.path()));
        // Folders start closed; one the user has not touched opens when it holds the open file.
        let is_open = |p: &str| match self.open_folders.get(&(id, p.to_string())) {
            Some(open) => *open,
            None => active
                .as_deref()
                .is_some_and(|a| a.starts_with(&format!("{p}/"))),
        };
        file_tree::visible(&rows, is_open)
            .into_iter()
            .map(|key| match rows[key].clone() {
                TreeRow::Folder { depth, name, path } => {
                    let opened = is_open(&path);
                    let mut counts = status::Counts::default();
                    let under = file_tree::files_under(&rows, key);
                    for i in &under {
                        counts.add(&entries[*i].0);
                    }
                    let total = under.len();
                    let toggle_path = path.clone();
                    div()
                        .id((id, key))
                        .flex()
                        .items_center()
                        .gap_1()
                        .pr_1()
                        .pl(px(4. + depth as f32 * 14.))
                        .radius_row()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.list_hover))
                        .child(
                            crate::ui::icons::inline(if opened {
                                crate::ui::icons::DISCLOSURE_OPEN
                            } else {
                                crate::ui::icons::DISCLOSURE_CLOSED
                            })
                            .text_color(theme.muted_foreground),
                        )
                        .child(
                            crate::ui::icons::row(crate::ui::icons::FOLDER)
                                .text_color(theme.muted_foreground),
                        )
                        .child(clip(SharedString::from(format!("{id}-dir-{key}")), name).flex_1())
                        .when(!opened && counts.total() > 0, |d| {
                            d.children(counts.chips(&theme))
                        })
                        .when(!opened && counts.total() == 0, |d| {
                            d.child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(total.to_string()),
                            )
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let key = (id, toggle_path.clone());
                            this.open_folders.insert(key, !opened);
                            cx.notify();
                        }))
                        .context_menu(crate::ui::menus::full(self.folder_menu(path, cx)))
                        .into_any_element()
                }
                TreeRow::File { depth, name, index } => {
                    let (b, _, src) = entries[index].clone();
                    row(key, depth + 1, b, name, src, cx)
                }
            })
            .collect()
    }

    fn view_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.entity().downgrade();
        let theme = cx.theme().clone();
        crate::ui::button::icon_segmented(
            "file-view",
            vec![
                crate::ui::button::IconSegment {
                    icon: icons::FILES_AS_PATHS,
                    tip: s::PATH_VIEW.into(),
                    chosen: !self.tree_view,
                },
                crate::ui::button::IconSegment {
                    icon: icons::FILES_AS_TREE,
                    tip: s::TREE_VIEW.into(),
                    chosen: self.tree_view,
                },
            ],
            move |i, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.tree_view = i == 1;
                    cx.notify();
                });
            },
            theme.border,
        )
    }

    fn render_detail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let pane = div()
            .id("detail")
            .key_context("Files")
            .track_focus(&self.files_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| window_focus(w, &this.files_focus, cx)),
            )
            .w(px(self.panels.detail))
            .flex_none()
            .h_full()
            .overflow_y_scrollbar()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .border_l_1()
            .border_color(theme.border);
        // While a commit is shown and the working tree has changes, one line says so with a way
        // back to them (maintainer, 2026-12-18).
        let in_flight = state.status.as_ref().map_or(0, |s| s.files.len());
        let pane = pane.when(
            state.selected_commit().is_some() && !state.wip_hidden() && in_flight > 0,
            |d| {
                d.child(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Info, cx)
                        // Edge to edge across the top of the panel: out past its padding.
                        .mx(rems(-0.75))
                        .mt(rems(-0.75))
                        .rounded_none()
                        .child(div().flex_1().min_w_0().child(format!(
                            "{in_flight} {}",
                            if in_flight == 1 {
                                s::WD_CHANGES_ONE
                            } else {
                                s::WD_CHANGES_MANY
                            }
                        )))
                        .child(crate::ui::toolbar::pointer(
                            crate::ui::button::secondary("wd-view", crate::ui::button::Size::Small)
                                .label(s::WD_VIEW)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.select(Selection::WorkingTree, cx)
                                })),
                            true,
                        )),
                )
            },
        );
        let heading = |t: String| {
            div()
                .pt_2()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(t)
        };
        match state.selected_commit() {
            Some(c) => {
                let id = c.id.clone();
                let comparing = matches!(&state.compare, Some((cid, _)) if *cid == c.id);
                let files: Vec<(String, String, PatchSource)> = match &state.compare {
                    Some((cid, files)) if *cid == c.id => files
                        .iter()
                        .map(|f: &ChangedFile| {
                            (
                                f.status.to_string(),
                                f.path.clone(),
                                PatchSource::Compare {
                                    id: c.id.clone(),
                                    file: f.clone(),
                                },
                            )
                        })
                        .collect(),
                    _ => match &state.commit_files {
                        Some((cid, files)) if *cid == c.id => files
                            .iter()
                            .map(|f: &ChangedFile| {
                                (
                                    f.status.to_string(),
                                    f.path.clone(),
                                    PatchSource::Commit {
                                        id: c.id.clone(),
                                        file: f.clone(),
                                    },
                                )
                            })
                            .collect(),
                        _ => Vec::new(),
                    },
                };
                let all = self.all_files && !comparing;
                let mut all_error = None;
                let files = if all {
                    let changed: HashMap<&str, char> = match &state.commit_files {
                        Some((cid, f)) if *cid == c.id => {
                            f.iter().map(|f| (f.path.as_str(), f.status)).collect()
                        }
                        _ => HashMap::new(),
                    };
                    match &self.all_files_list {
                        Some((cid, Ok(list))) if *cid == c.id => list
                            .iter()
                            .map(|p| {
                                (
                                    changed
                                        .get(p.as_str())
                                        .map(|c| c.to_string())
                                        .unwrap_or_default(),
                                    p.clone(),
                                    PatchSource::Blob {
                                        rev: c.id.clone(),
                                        path: p.clone(),
                                    },
                                )
                            })
                            .collect(),
                        Some((cid, Err(e))) if *cid == c.id => {
                            all_error = Some(e.clone());
                            Vec::new()
                        }
                        _ => Vec::new(),
                    }
                } else {
                    files
                };
                let loading = if all {
                    all_error.is_none()
                        && !matches!(&self.all_files_list, Some((cid, _)) if *cid == c.id)
                } else {
                    !comparing && !matches!(&state.commit_files, Some((cid, _)) if *cid == c.id)
                };
                let count = files.len();
                let rows = self.file_rows(
                    if all { "afile" } else { "cfile" },
                    ListKind::Commit,
                    files,
                    cx,
                );
                let message = match &state.commit_message {
                    Some((mid, m)) if *mid == c.id => {
                        let (subject, body) = m.split_once('\n').unwrap_or((m.as_str(), ""));
                        Some((subject.to_string(), body.trim().to_string()))
                    }
                    _ => None,
                };
                let (subject, body) = message.unwrap_or((c.subject.clone(), String::new()));
                pane.child(
                    // Wraps rather than clips: the whole message is the point of this pane.
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.render_message(&format!("{}s", c.id), &subject, cx)),
                )
                .when(!body.is_empty(), |p| {
                    p.child(div().text_xs().child(self.render_message(
                        &format!("{}b", c.id),
                        &body,
                        cx,
                    )))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(avatar_face(
                            self.avatars.get(&c.author_email),
                            &c.author_name,
                            px(36.),
                            &theme,
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(clip("detail-author", c.author_name.clone()))
                                .child(
                                    clip(
                                        "detail-email",
                                        format!(
                                            "{} · {}",
                                            c.author_email,
                                            time::relative(c.author_time, time::now())
                                        ),
                                    )
                                    .text_xs()
                                    .text_color(theme.muted_foreground),
                                ),
                        ),
                )
                .children(self.render_signature(&c.id, cx))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .font_family(theme.mono_font_family.clone())
                        .child(format!("{} {}", s::COMMIT, &c.id[..8]))
                        .child(format!(
                            "{} {}",
                            s::PARENTS,
                            c.parents
                                .iter()
                                .map(|p| p[..8].to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )),
                )
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("copy-sha", crate::ui::button::Size::Regular)
                        .icon(crate::ui::icons::COPY)
                        .label(s::COMMIT_ID_BUTTON)
                        .tooltip(s::COPY_SHA)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
                        }),
                    true,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(heading(format!(
                            "{} ({count})",
                            if comparing {
                                s::COMPARED_WITH_WORKTREE
                            } else if all {
                                s::ALL_FILES
                            } else {
                                s::CHANGED_FILES
                            }
                        )))
                        .when(!all, |d| d.child(self.view_toggle(cx))),
                )
                .when(!comparing, |p| {
                    let weak = cx.entity().downgrade();
                    p.child(crate::ui::button::segmented(
                        "files-scope",
                        vec![
                            crate::ui::button::Segment::new(s::FILES_CHANGED_ONLY, !all),
                            crate::ui::button::Segment::new(s::FILES_ALL, all)
                                .tip(s::FILES_ALL_TIP),
                        ],
                        crate::ui::button::Size::Small,
                        move |i, _, cx| {
                            let _ = weak.update(cx, |this, cx| this.set_all_files(i == 1, cx));
                        },
                    ))
                })
                .when_some(all_error, |p, e| {
                    p.child(div().text_color(theme.danger).child(e))
                })
                .when(comparing, |p| {
                    p.child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary(
                            "end-compare",
                            crate::ui::button::Size::Regular,
                        )
                        .label(s::SHOW_COMMIT_CHANGES)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(st) = this.repo.as_mut() {
                                st.compare = None;
                            }
                            this.close_diff(cx);
                        })),
                        true,
                    ))
                    .when(count == 0, |p| {
                        p.child(
                            div()
                                .text_color(theme.muted_foreground)
                                .child(s::NO_DIFFERENCES),
                        )
                    })
                })
                .when(loading, |p| {
                    p.child(crate::ui::pattern::loading(s::LOADING, cx))
                })
                .children(rows)
                .into_any_element()
            }
            None => div()
                .id("detail")
                .w(px(self.panels.detail))
                .flex_none()
                .h_full()
                .border_l_1()
                .border_color(theme.border)
                .when(state.repo.bare, |d| {
                    d.p_3()
                        .text_color(theme.muted_foreground)
                        .child(s::BARE_NO_WORK_TREE)
                })
                .when(!state.repo.bare, |d| d.child(self.render_working_tree(cx)))
                .into_any_element(),
        }
    }

    fn render_log(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let entries = self.log.snapshot();
        div()
            .id("command-log")
            .h(px(crate::ui::layout::LOG_HEIGHT))
            .flex_none()
            .border_t_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(format!("{} ({})", s::COMMAND_LOG, entries.len())),
            )
            .child(
                div()
                    .id("command-log-list")
                    .flex_1()
                    .overflow_y_scrollbar()
                    .px_3()
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .children(
                        entries
                            .into_iter()
                            .rev()
                            .take(500)
                            .enumerate()
                            .map(|(i, e)| {
                                let ok = e.exit_code == Some(0);
                                let muted = e.background && ok;
                                let cmd = e.display.clone();
                                div()
                                    .id(("log", i))
                                    .flex()
                                    .flex_col()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.list_hover))
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            cmd.clone(),
                                        ))
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_color(if ok {
                                                        theme.success
                                                    } else {
                                                        theme.danger
                                                    })
                                                    .child(
                                                        e.exit_code
                                                            .map_or("✗".to_string(), |c| {
                                                                c.to_string()
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                div().text_color(theme.muted_foreground).child(
                                                    format!("{:>5}ms", e.duration.as_millis()),
                                                ),
                                            )
                                            .child(
                                                div()
                                                    .when(muted, |d| {
                                                        d.text_color(theme.muted_foreground)
                                                    })
                                                    .child(e.display),
                                            ),
                                    )
                                    .when(!ok && !e.stderr.is_empty(), |d| {
                                        d.child(
                                            div().pl_4().text_color(theme.danger).child(e.stderr),
                                        )
                                    })
                            }),
                    ),
            )
    }
}

fn badge(f: &FileEntry, staged: bool) -> String {
    match &f.state {
        FileState::Tracked { index, worktree } => if staged {
            index.letter()
        } else {
            worktree.letter()
        }
        .to_string(),
        FileState::Untracked => "?".into(),
        FileState::Ignored => "!".into(),
        FileState::Conflicted { .. } => "U".into(),
    }
}

/// An author picture, or their initials on a colour picked from their name while it loads or
/// when they have none.
pub fn avatar_face(
    avatar: Option<Avatar>,
    name: &str,
    size: Pixels,
    theme: &gpui_kit::component::Theme,
) -> AnyElement {
    if let Some(Avatar::Image(path)) = avatar {
        return img(path)
            .size(size)
            .flex_none()
            .rounded_full()
            .into_any_element();
    }
    let palette = [
        theme.chart_1,
        theme.chart_2,
        theme.chart_3,
        theme.chart_4,
        theme.chart_5,
    ];
    let pick = name
        .bytes()
        .fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    crate::ui::labels::circle_badge(
        avatar::initials(name),
        size,
        palette[pick % palette.len()],
        gpui_kit::white(),
        0.45,
    )
}

/// The app icon for the welcome screen (`assets/icon`, rendered from `icon.svg`).
pub(crate) fn app_icon() -> std::sync::Arc<Image> {
    static ICON: std::sync::OnceLock<std::sync::Arc<Image>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        std::sync::Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../assets/icon/icon-256.png").to_vec(),
        ))
    })
    .clone()
}

/// What a panel or column splitter drag carries (the drag itself is in `Tab::splitter`).
#[derive(Clone)]
pub(super) struct SplitDrag;

impl Render for SplitDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// How strongly a graph row that does not match the search shows (1 is full).
const SEARCH_DIM: f32 = 0.4;

/// Every left panel section's key, for "Collapse all" / "Expand all".
const SECTIONS: [&str; 9] = [
    "local",
    "remote",
    "tags",
    "stashes",
    "hooks",
    "worktrees",
    "submodules",
    "prs",
    "issues",
];

/// The right-click menu on a commit row: copy, create branch or tag here, checkout, then the
/// history operations (`history::commit_history_items`).
fn commit_menu(
    weak: WeakEntity<Tab>,
    id: String,
    subject: String,
    is_head: bool,
    is_root: bool,
    marked: usize,
    github: Option<String>,
) -> impl Fn(
    gpui_kit::component::menu::PopupMenu,
    &mut Window,
    &mut Context<gpui_kit::component::menu::PopupMenu>,
) -> gpui_kit::component::menu::PopupMenu
+ 'static {
    // The everyday items at the top; related actions grouped into submenus (Reset, Rebase,
    // Compare, Tag, Patch, Bisect, Copy), every item with an icon (maintainer, 2026-12-16).
    move |menu, window, cx| {
        let action =
            |label: &'static str, f: fn(&mut Tab, String, &mut Window, &mut Context<Tab>)| {
                commit_action(&weak, label, &id, f)
            };
        let menu = menu
            .item(action(s::CREATE_BRANCH_HERE, Tab::create_branch_at))
            .item(action(s::CHECKOUT_DETACHED, Tab::checkout_commit))
            .item(action(s::CHERRY_PICK_MENU, Tab::cherry_pick).disabled(is_head))
            .item(action(s::REVERT_MENU, Tab::revert_commit))
            .item(if is_head {
                action(s::EDIT_MESSAGE_MENU, Tab::edit_message)
            } else {
                action(s::EDIT_MESSAGE_MENU, Tab::reword_older)
            });
        let menu = rebase::commit_marked_items(menu, &weak, marked).separator();
        let (w, i) = (weak.clone(), id.clone());
        let menu = crate::ui::menus::sub(menu, s::RESET_MENU, window, cx, move |m, _, _| {
            history::reset_items(m, &w, &i)
        });
        let (w, i) = (weak.clone(), id.clone());
        let menu = crate::ui::menus::sub(menu, s::REBASE_SUBMENU, window, cx, move |m, _, _| {
            rebase::commit_rebase_items(m, &w, &i, is_head, is_root).item(commit_action(
                &w,
                s::DROP_MENU,
                &i,
                Tab::drop_commit,
            ))
        });
        let (w, i) = (weak.clone(), id.clone());
        let menu = crate::ui::menus::sub(menu, s::COMPARE_SUBMENU, window, cx, move |m, _, _| {
            let m = m
                .item(commit_action(
                    &w,
                    s::COMPARE_WITH_CURRENT,
                    &i,
                    Tab::compare_with_current,
                ))
                .item(commit_action(
                    &w,
                    s::COMPARE_MENU,
                    &i,
                    Tab::compare_with_worktree,
                ));
            explore::commit_explore_items(m, &w, &i, marked)
        });
        let (w, i) = (weak.clone(), id.clone());
        let menu = crate::ui::menus::sub(menu, s::TAG_SUBMENU, window, cx, move |m, _, _| {
            m.item(commit_action(&w, s::CREATE_TAG_HERE, &i, |t, id, w, cx| {
                t.create_tag_at(id, false, w, cx)
            }))
            .item(commit_action(
                &w,
                s::CREATE_ANNOTATED_TAG_HERE,
                &i,
                |t, id, w, cx| t.create_tag_at(id, true, w, cx),
            ))
        });
        let (w, i) = (weak.clone(), id.clone());
        let menu = crate::ui::menus::sub(menu, s::PATCH_SUBMENU, window, cx, move |m, _, _| {
            history::patch_items(m, &w, &i)
        });
        let (w, i) = (weak.clone(), id.clone());
        let menu = crate::ui::menus::sub(menu, s::BISECT_SUBMENU, window, cx, move |m, _, _| {
            history::bisect_items(m, &w, &i)
        });
        let menu = menu
            .item(action(s::WT_CREATE, |t, id, w, cx| {
                t.create_worktree(id, None, w, cx)
            }))
            .separator();
        let (full, subject) = (id.clone(), subject.clone());
        let link = history::commit_link(github.clone(), &id);
        crate::ui::menus::sub(menu, s::COPY_SUBMENU, window, cx, move |m, _, _| {
            let copy = |label: &'static str, text: Option<String>| {
                crate::ui::menus::item(label)
                    .disabled(text.is_none())
                    .on_click(move |_, _, cx| {
                        if let Some(t) = &text {
                            cx.write_to_clipboard(ClipboardItem::new_string(t.clone()))
                        }
                    })
            };
            let short = full.get(..8).unwrap_or(&full).to_string();
            m.item(copy(s::COPY_SHA, Some(full.clone())))
                .item(copy(s::COPY_SHORT_SHA, Some(short)))
                .item(copy(s::COPY_SUBJECT, Some(subject.clone())))
                .item(copy(s::COPY_COMMIT_LINK, link.clone()))
        })
    }
}

/// A commit-menu item that calls a workspace action with the commit id.
/// The toolbar's zoom pill, shown while the zoom is not 100%: the percentage, opening the zoom
/// controls.
fn render_zoom_pill(scale: u32) -> impl IntoElement {
    gpui_kit::component::popover::Popover::new("zoom-pill")
        .trigger(
            crate::ui::button::secondary("zoom-pill-button", crate::ui::button::Size::Small)
                .label(format!("{scale}%"))
                .tooltip(s::ZOOM_PILL_TIP),
        )
        .content(move |_, _, cx| {
            let scale = cx.global::<app_state::AppState>().settings.scale();
            tools::scale_controls(scale, "zoom-pop")
        })
}

/// One zoom step up or down (Ctrl+wheel in `shell`).
pub fn zoom_step(cx: &mut App, up: bool) {
    tools::zoom(cx, up)
}

fn commit_action(
    weak: &WeakEntity<Tab>,
    label: &'static str,
    id: &str,
    f: fn(&mut Tab, String, &mut Window, &mut Context<Tab>),
) -> PopupMenuItem {
    let (weak, id) = (weak.clone(), id.to_string());
    crate::ui::menus::item(label).on_click(move |_, window, cx| {
        let _ = weak.update(cx, |this, cx| f(this, id.clone(), window, cx));
    })
}
