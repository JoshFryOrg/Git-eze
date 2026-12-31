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
mod activity;
mod ai;
mod ai_assist;
mod alias;
mod bisect;
mod branches;
mod clone;
mod conflicts;
mod diff_select;
mod diff_view;
mod diff_wrap;
mod drafts;
mod drop;
mod editor;
mod explore;
mod file_preview;
mod finder;
mod flow_editor;
mod flows;
mod folders;
mod github;
mod history;
mod large;
mod notices;
mod precommit;
mod preview;
mod publish;
mod review;
mod signin;
mod signin_dialog;
mod signin_git;
mod signing;
mod stacks;
mod staging;
pub(super) mod terminal;
mod tidy;
mod timeline;
mod tools;
#[cfg(test)]
pub(super) mod ui_tests;
#[cfg(test)]
mod ui_tests_conflicts;
#[cfg(test)]
mod ui_tests_ease;
#[cfg(test)]
mod ui_tests_files;
#[cfg(test)]
mod ui_tests_finding;
#[cfg(test)]
mod ui_tests_flow;
#[cfg(test)]
mod ui_tests_flows;
#[cfg(test)]
mod ui_tests_forge;
#[cfg(test)]
mod ui_tests_lists;
#[cfg(test)]
mod ui_tests_looks;
#[cfg(test)]
mod ui_tests_net;
#[cfg(test)]
mod ui_tests_previews;
#[cfg(test)]
mod ui_tests_repos;
#[cfg(test)]
mod ui_tests_runs;
#[cfg(test)]
mod ui_tests_safety;
#[cfg(test)]
mod ui_tests_select;
#[cfg(test)]
mod ui_tests_split;
#[cfg(test)]
mod ui_tests_terminal;
#[cfg(test)]
mod ui_tests_updates;
#[cfg(test)]
mod ui_tests_wrap;
mod updates;
mod updates_notes;
mod welcome;
mod why;
mod worktrees;
pub(crate) use drafts::save as save_drafts;

use staging::{CommitBox, ListKind};

/// Where Settings say `claude` and `codex` are.
type AiPaths = (Option<PathBuf>, Option<PathBuf>);

use super::app_state;
use super::autoscroll::{self, AutoScroll};
use super::graph_view::{self, graph_cell};
use super::keymap::*;
use super::labels::{ChipRoom, RemotePics, clip, label_chip_plain, text_width};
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

/// A ref label's height on a graph row: 2px of the row above and below it.
pub fn chip_height(theme: &gpui_kit::component::Theme) -> f32 {
    row_height(theme) - 4.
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

mod actions;
mod commit_menus;
mod detail;
mod diff_pane;
mod graph_rows;
mod layout_view;
mod lifecycle;
mod loading;
mod message_edit;
mod moving;
mod picked;
mod rebase;
mod repo_sets;
mod settings;
mod split_commits;
mod start_run;
mod toolbar_view;
use commit_menus::commit_menu;

pub fn bind_keys(cx: &mut App) {
    rebase::bind_rebase_keys(cx);
    split_commits::bind_split_keys(cx);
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

/// What a tab shows beside its title about its repository.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TabMark {
    /// The operation git has paused there, in words.
    pub paused: Option<&'static str>,
    /// Files with uncommitted changes.
    pub changed: usize,
}

pub struct Tab {
    /// This view's id, for the shared repository list.
    id: EntityId,
    focus: FocusHandle,
    settings: Settings,
    log: CommandLog,
    git_version: Result<String, String>,
    repo: Option<RepoState>,
    open_error: Option<String>,
    /// The recent folder that just failed to open because it is gone: the error offers to
    /// take it off the list.
    missing_recent: Option<PathBuf>,
    /// The folder this tab was opened for but could not open (a drive not plugged in): the tab
    /// keeps it, so the next start tries again, until it is closed or opens something else.
    unopened: Option<PathBuf>,
    /// The folder being opened while `repo` is its provisional stand-in (`Repo::provisional`):
    /// the repository screen shows in the click's own frame and fills in when git answers.
    opening: Option<PathBuf>,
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
    /// The open diff's syntax colours, kept so a change of word marks rebuilds the rows with them.
    diff_colours: Option<std::sync::Arc<crate::app::diff_rows::Colours>>,
    diff_shown: Option<std::rc::Rc<crate::git::patch::FilePatch>>,
    /// Old and new side by side rather than one column.
    diff_split: bool,
    /// How finely changed lines are compared (`None`: whole lines only).
    diff_words: Option<crate::app::word_diff::Unit>,
    diff_scroll: UniformListScrollHandle,
    /// "Wrap lines" and the list drawn while it is on.
    diff_wrap: diff_wrap::Wrap,
    /// A line selection is being dragged.
    diff_drag: Option<diff_view::Dragging>,
    /// A drag past the diff's top (false) or bottom (true), and the scrolling it does.
    diff_drag_past: Option<bool>,
    _diff_drag_task: Option<Task<()>>,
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
    /// The built-in terminal, under the panes.
    dock: terminal::Dock,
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
    /// The width that shows every lane, which may be more than the column has.
    graph_lanes_width: f32,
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
    /// The main folder of the repository, when a linked worktree of it is open (the tab shows an
    /// icon and leads with the repository's name).
    worktree_of: Option<PathBuf>,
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
    /// What the commits picked with Ctrl or Shift change together, for the right panel.
    picked: Option<picked::Picked>,
    /// The open diff's patch, parsed for hunk and line staging (working-tree diffs).
    diff_patch: Option<crate::git::patch::FilePatch>,
    commit_box: CommitBox,
    /// A write is running.
    busy: bool,
    /// The last write's error, shown above the commit box.
    op_error: Option<String>,
    /// `claude` was found for "Write with AI" (looked up once per tab).
    ai_found: std::cell::RefCell<Option<(AiPaths, crate::ai::Found)>>,
    /// Settings' AI status line (`claude auth status`), read when Settings opens.
    ai_status: Option<String>,
    /// The open API key dialog's field.
    ai_key_input: Option<Entity<gpui_kit::component::input::InputState>>,
    /// Claude's commit message while it streams and until it is used or discarded.
    ai_draft: Option<ai::AiDraft>,
    /// A refresh was asked for while one was running.
    refresh_pending: bool,
    /// The file row under the pointer: (list id, row key).
    hovered_row: Option<(&'static str, usize)>,
    /// The diff's line selection, kept here because any click (a hunk-bar button included)
    /// clears the diff's own copy.
    line_selection: Option<(diff_view::LineAt, diff_view::LineAt)>,
    /// Text picked in the diff, character by character; its lines are `line_selection`.
    text_pick: Option<crate::app::text_pick::TextPick>,
    /// The graph row whose ref labels are expanded (the pointer is over them).
    hovered_refs: Option<usize>,
    /// The pointer left the expanded labels while a right-click menu opened from one was up:
    /// they stay until the menu closes, or the menu (its trigger) would vanish with them.
    refs_held: bool,
    /// The long command running now (fetch, pull, push, clone) and its progress.
    progress: Option<crate::git::runner::Progress>,
    /// What the user's action is doing, shown until its result is on screen (`activity`).
    activity: Option<activity::Activity>,
    activity_ids: u64,
    /// What it finished ("Pushed"), shown for a moment more.
    activity_done: Option<SharedString>,
    /// The words for the write about to start.
    next_doing: Option<(s::Doing, SharedString)>,
    /// A saved view's search, applied on the next frame (`Some(None)` closes the search).
    view_search: Option<Option<crate::git::search::Query>>,
    _progress_task: Option<Task<()>>,
    /// The background fetch timer (none when the interval setting is 0).
    _fetch_task: Option<Task<()>>,
    /// A short success message (a patch saved), shown until dismissed or the next write.
    op_notice: Option<String>,
    /// The CI run just started, with the notice that says so.
    started_run: Option<(String, crate::forge::CheckRun)>,
    #[cfg(test)]
    run_form: Option<Entity<start_run::RunForm>>,
    /// A test's own flow file, and what the flow dialogs last showed.
    #[cfg(test)]
    test_flows: Option<PathBuf>,
    #[cfg(test)]
    flow_preview: Option<Entity<flows::Preview>>,
    #[cfg(test)]
    flow_editor: Option<Entity<flow_editor::FlowEditor>>,
    #[cfg(test)]
    flow_stopped: Option<(usize, Option<String>)>,
    /// The first commit picked to start a bisect, and what it was marked (N2h).
    bisect_first: Option<(String, crate::git::bisect::Mark)>,
    /// A commit or push stopped by a hook, with Retry.
    hook_failure: Option<history::HookFailure>,
    /// The interactive rebase editor, shown in place of the graph while open.
    rebase: Option<rebase::RebaseEditor>,
    /// The uncommitted changes being split into commits, in place of the graph.
    split: Option<split_commits::SplitEditor>,
    /// Commits marked with Ctrl+click or Shift+click in the graph (for cherry-pick and squash of
    /// several).
    marked: Vec<String>,
    /// Where a keyboard run of picked commits started (a commit's index), while Shift+Up/Down
    /// grow it; a plain move or a click ends it.
    pick_anchor: Option<usize>,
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
    side_filter: branches::SideFilter,
    /// Commits' messages being edited, each with what is typed so far.
    message_edits: Vec<message_edit::MessageEdit>,
    /// A link in a commit message was just followed, so the click is not about editing it.
    message_link: std::rc::Rc<std::cell::Cell<bool>>,
    side_rows: std::rc::Rc<Vec<branches::SideItem>>,
    /// The graph row whose right-click menu is open, drawn marked meanwhile.
    menu_row: Option<usize>,
    /// The pull request shown in place of the graph, per window.
    pr_view: Option<github::PrView>,
    /// The issue shown in place of the graph, per window.
    issue_view: Option<github::IssueView>,
    /// Comments on lines gathered for one review per pull request (D4), sent with Submit
    /// review; kept while the pull request is closed and opened again.
    pending_reviews: HashMap<u64, Vec<crate::forge::NewReviewComment>>,
    /// A merge, rebase, cherry-pick or revert has just stopped (the last refresh found it): the
    /// next graph merge selects the working copy, so its conflicts and Continue / Abort show
    /// (maintainer, 2026-12-21).
    op_started: bool,
    /// A CI run's log shown in place of the graph (plan phase 6).
    log_view: Option<github::LogView>,
    /// Pictures in pull request and issue text asked for this session (D1), by address.
    pictures: crate::forge::pictures::Store,
    /// A stand-in provider for UI tests (pictures); the real one comes from the repository.
    #[cfg(test)]
    test_forge: Option<std::sync::Arc<dyn crate::forge::Forge>>,
    /// Which issues the Issues section shows.
    issue_filter: crate::app::github_state::IssueFilter,
    /// The comment box under an open pull request's or issue's conversation; made on first
    /// render (it needs the window).
    comment_box: Option<Entity<gpui_kit::component::input::TextareaState>>,
    /// The timer that reads GitHub again while the window is focused.
    _gh_task: Option<Task<()>>,
    /// The commit search over the graph (Ctrl+F), per window.
    search: Option<explore::SearchBar>,
    /// File history, blame or a comparison, shown in place of the graph.
    explore: Option<explore::Explore>,
    /// A commit to select once the graph has loaded far enough, and whether to say so when it
    /// is not there.
    pending_jump: Option<(String, bool)>,
    /// Two commits to pick together (a menu's compare) once the graph has read both.
    pending_pair: Option<(String, String)>,
    /// The file rows the right panel drew, top to bottom, each with its list: what Up and Down
    /// step through, so they always follow the screen (lists, folder tree, closed folders).
    shown_files: std::cell::RefCell<Vec<(staging::ListKind, PatchSource)>>,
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
    /// The folder whose words the commit box holds (`drafts`).
    draft_root: Option<PathBuf>,
    _draft_task: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl Tab {
    /// Opens a repository here, unless it is already open in another tab or window: that one is
    /// brought forward instead.
    fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.open_with(path, true, cx);
    }

    /// Opens a repository here; `focus_existing` brings forward another view of it instead.
    fn open_with(&mut self, path: PathBuf, focus_existing: bool, cx: &mut Context<Self>) {
        // Opening asks git (a rev-parse): awaited, so the UI thread never waits on it.
        let (git, log) = (self.settings.git(), self.log.clone());
        if self.repo.is_none() {
            self.repo = Some(crate::app::repo_view::RepoState::new(Repo::provisional(
                &git, &path, &log,
            )));
            self.opening = Some(path.clone());
            self.open_error = None;
            self.missing_recent = None;
            self.unopened = None;
            cx.emit(TabEvent::Changed);
            cx.notify();
        }
        cx.spawn(async move |this, cx| {
            // The disk is asked off the UI thread; git is only awaited.
            let is_dir = cx
                .background_spawn({
                    let path = path.clone();
                    async move { path.is_dir() }
                })
                .await;
            let result = Repo::open_folder(&git, &path, is_dir, &log).await;
            let _ = this.update(cx, |this, cx| this.opened(path, focus_existing, result, cx));
        })
        .detach();
    }

    /// This tab's command log.
    pub fn command_log(&self) -> CommandLog {
        self.log.clone()
    }

    /// The open repository's folder.
    pub fn root(&self) -> Option<PathBuf> {
        self.repo.as_ref().map(|s| s.repo.root.clone())
    }

    /// The folder the session keeps for this tab: the open repository's, or the one that could
    /// not open.
    pub fn session_folder(&self) -> Option<PathBuf> {
        self.root().or_else(|| self.unopened.clone())
    }

    /// The tab shows a worktree icon: this tab is a linked worktree.
    pub fn is_linked_worktree(&self) -> bool {
        self.repo.is_some() && self.worktree_of.is_some()
    }

    /// What the tab's mark says: a paused operation, uncommitted changes, or neither.
    pub fn tab_mark(&self) -> TabMark {
        let Some(st) = self.repo.as_ref() else {
            return TabMark::default();
        };
        TabMark {
            paused: st.in_progress.map(history::panels::paused_words),
            changed: st.status.as_ref().map_or(0, |s| s.files.len()),
        }
    }

    /// What the tab shows: the repository's name (or "New tab") and, for a linked worktree, the
    /// worktree's own (maintainer, 2026-12-31: a worktree's folder name stood in for the
    /// repository's, so the tab no longer said which repository it was).
    pub fn tab_names(&self, cx: &App) -> (String, Option<String>) {
        let Some(folder) = self.session_folder() else {
            return (s::NEW_TAB.to_string(), None);
        };
        let settings = app_state::settings(cx);
        let own = settings.repo_name(&folder);
        match self.worktree_of.as_ref().filter(|_| self.repo.is_some()) {
            Some(main) => (settings.repo_name(main), Some(own)),
            None => (own, None),
        }
    }

    /// The tab's names on one line, for the window's title and lists of tabs.
    pub fn tab_title(&self, cx: &App) -> String {
        match self.tab_names(cx) {
            (repo, Some(worktree)) => format!("{repo} · {worktree}"),
            (repo, None) => repo,
        }
    }

    /// Gives this tab the keyboard.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.welcome {
            Some(w) => window.focus(&w.focus, cx),
            None => window.focus(&self.focus, cx),
        }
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

    fn close_diff(&mut self, cx: &mut Context<Self>) {
        self.diff_extra = None;
        self.diff_find = None;
        if self.diff_open.take().is_some() {
            self.diff_patch = None;
            self.diff_rows = None;
            self.diff_shown = None;
            self.line_selection = None;
            self.text_pick = None;
            cx.notify();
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

pub use moving::Moved;

impl Render for Tab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(q) = self.view_search.take() {
            self.restore_view_search(q, window, cx);
        }
        if self.poll_videos(cx) {
            window.request_animation_frame();
        }
        self.bring_draft(window, cx);
        let theme = cx.theme().clone();
        self.window_handle = Some(window.window_handle());
        let width = crate::ui::zoom::unzoom(window.viewport_size().width);
        self.compact = width < layout::COMPACT;
        self.narrow = width < layout::NARROW;
        self.welcome_follow_repo();
        if self.comment_box.is_none() && (self.pr_view.is_some() || self.issue_view.is_some()) {
            self.comment_box = Some(github::comment_box(window, cx));
        }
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
            .map(|d| self.bind_tab_actions(d, cx))
            // While autoscrolling, the pointer is followed anywhere in the window, and any button
            // press stops it (the middle button's own toggle is handled on the graph).
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                this.drag_terminal(e, cx);
                if let Some(auto) = this.autoscroll.as_mut() {
                    auto.pointer = e.position;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.drop_terminal_edge(cx)),
            )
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
            .children(self.render_update_banner(cx))
            .child(self.render_toolbar(cx))
            .child(div().flex_1().min_h_0().overflow_hidden().child(body))
            .children(self.render_terminal(window, cx))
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
    /// A toolbar button: its icon, and its label beside it (on a narrow window the label is the
    /// tooltip instead).
    pub(super) fn tool(
        &self,
        id: &'static str,
        icon: IconName,
        label: impl Into<SharedString>,
    ) -> crate::ui::toolbar::ToolbarButton {
        crate::ui::button::toolbar(id, icon, label, self.narrow).running(self.spins(id))
    }

    /// The panel widths and graph columns: as being dragged, else as saved.
    pub(super) fn layout_prefs(&self, cx: &App) -> crate::app::settings::LayoutPrefs {
        if let Some(live) = &self.live_layout {
            return live.clone();
        }
        let st = app_state::settings(cx);
        // Column widths are remembered per repository; panels are shared by every window.
        let mut prefs = match self.root().and_then(|r| st.repo(&r).columns) {
            Some(c) => st.layout.clone().with_columns(c),
            None => st.layout.clone(),
        };
        // A width saved before the labels' column had its own minimum.
        prefs.refs_width = prefs.refs_width.max(layout::REFS_MIN);
        prefs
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
        let (h, lane) = state.wip_lane()?;
        if i > h {
            return None;
        }
        let row = &state.rows[h];
        Some(graph_view::WipLine {
            column: lane,
            to: row.column,
            color: graph_view::lane_color(&graph_view::lane_palette(theme), row.color),
            ends_here: i == h,
        })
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
