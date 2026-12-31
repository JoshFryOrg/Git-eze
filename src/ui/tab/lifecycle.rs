//! Opening a repository, refreshing it, and choosing what is shown.

use super::*;
use crate::app::diff_rows::{Colours, DiffRows};
use crate::git::diff::Side;
use crate::ui::zoom::px;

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
        let side_filter = branches::SideFilter::new(window, cx);
        let diff_split = settings.diff_split;
        let diff_wrap = diff_wrap::Wrap::new(settings.diff_wrap);
        let mut this = Self {
            id: cx.entity_id(),
            focus,
            settings,
            log,
            git_version,
            repo: None,
            open_error: None,
            missing_recent: None,
            unopened: None,
            opening: None,
            show_log: false,
            show_timeline: false,
            timeline: None,
            graph_scroll: UniformListScrollHandle::new(),
            autoscroll: None,
            _autoscroll_task: None,
            avatars: Avatars::default(),
            diff_rows: None,
            diff_colours: None,
            diff_shown: None,
            diff_split,
            diff_words: Some(crate::app::word_diff::Unit::Words),
            diff_scroll: UniformListScrollHandle::new(),
            diff_wrap,
            diff_drag: None,
            diff_drag_past: None,
            _diff_drag_task: None,
            diff_open: None,
            diff_error: None,
            diff_loading: false,
            _diff_task: None,
            _commit_task: None,
            tree_view: false,
            splitter: None,
            dock: Default::default(),
            live_layout: None,
            panels: layout::panels(1280., &Default::default()),
            sidebar_peek: false,
            compact: false,
            narrow: false,
            graph_cols: GraphColumn::ALL.to_vec(),
            graph_width: graph_view::cell_width(1),
            graph_lanes_width: graph_view::cell_width(1),
            graph_mode: layout::GraphMode::Full { margin: 0. },
            graph_h: ScrollHandle::new(),
            toolbar_h: ScrollHandle::new(),
            diff_head_h: ScrollHandle::new(),
            diff_extra_scroll: ScrollHandle::new(),
            worktree_of: None,
            wip_chosen: false,
            open_folders: HashMap::new(),
            all_files: false,
            all_files_list: None,
            picked: None,
            diff_patch: None,
            commit_box,
            busy: false,
            op_error: None,
            ai_found: Default::default(),
            ai_status: None,
            ai_key_input: None,
            ai_draft: None,
            refresh_pending: false,
            activity: None,
            activity_ids: 0,
            activity_done: None,
            next_doing: None,
            view_search: None,
            hovered_row: None,
            line_selection: None,
            text_pick: None,
            hovered_refs: None,
            refs_held: false,
            progress: None,
            _progress_task: None,
            _fetch_task: None,
            op_notice: None,
            started_run: None,
            #[cfg(test)]
            run_form: None,
            #[cfg(test)]
            test_flows: None,
            #[cfg(test)]
            flow_preview: None,
            #[cfg(test)]
            flow_editor: None,
            #[cfg(test)]
            flow_stopped: None,
            bisect_first: None,
            hook_failure: None,
            rebase: None,
            split: None,
            marked: Vec::new(),
            pick_anchor: None,
            conflict: None,
            pr_filter: Default::default(),
            collapsed: Default::default(),
            closed_folders: Default::default(),
            side_filter,
            message_edits: Vec::new(),
            message_link: Default::default(),
            side_list: ListState::new(0, ListAlignment::Top, px(200.)),
            side_rows: Default::default(),
            menu_row: None,
            pr_view: None,
            issue_view: None,
            issue_filter: Default::default(),
            log_view: None,
            pictures: Default::default(),
            #[cfg(test)]
            test_forge: None,
            pending_reviews: Default::default(),
            op_started: false,
            comment_box: None,
            _gh_task: None,
            search: None,
            explore: None,
            pending_jump: None,
            pending_pair: None,
            shown_files: Default::default(),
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
            draft_root: None,
            _draft_task: None,
            _subs: Vec::new(),
        };
        // Settings are shared by every window: follow changes made in any of them.
        this._subs
            .push(cx.observe_global::<app_state::AppState>(|this, cx| {
                let s = app_state::settings(cx);
                if *s != this.settings {
                    let interval =
                        s.background_fetch_minutes != this.settings.background_fetch_minutes;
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
            drafts::save(cx);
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

    /// The answer to [`Self::open_with`]: shows the repository, or why it could not open.
    pub(in crate::ui::tab) fn opened(
        &mut self,
        path: PathBuf,
        focus_existing: bool,
        result: Result<Repo, GitError>,
        cx: &mut Context<Self>,
    ) {
        // The stand-in goes: the real repository takes its place below, or the welcome screen
        // shows why it could not open.
        if self.opening.take().is_some() {
            self.repo = None;
        }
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
                    // This tab stays as it was.
                    self.switch_opened(false);
                    cx.emit(TabEvent::Duplicate);
                    return;
                }
                let root = repo.root.clone();
                self.worktree_of = crate::git::worktree::main_folder(&root);
                app_state::update_settings(cx, |s| s.touch_recent(&root));
                if let Some(old) = self.root().filter(|old| *old != root) {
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
                self.missing_recent = None;
                self.unopened = None;
                self.pr_view = None;
                self.issue_view = None;
                // A run log and a pending review belong to the provider of the repository they
                // were opened in: carried over, they would show (and act on) the wrong one.
                self.log_view = None;
                self.pending_reviews.clear();
                self.explore = None;
                self.search = None;
                self.pending_jump = None;
                self.pending_pair = None;
                self.repo_page = None;
                self.settings_page = None;
                self.nav.clear();
                let prefs = app_state::settings(cx).repo(&root);
                // Another worktree of the repository already open here shares its commits,
                // branches and remotes: keep them on screen and swap only what belongs to the
                // folder, so the switch feels like a checkout rather than a reopen (maintainer,
                // 2026-12-18). The refresh below brings the new folder's status and HEAD.
                // A tab moved from another window arrives with its repository as it was.
                let same = |s: &RepoState| s.repo.root == root;
                let sibling = self.repo.take().filter(|s| {
                    same(s)
                        || s.worktrees
                            .iter()
                            .any(|w| crate::git::worktree::same_path(&w.path, &root))
                });
                let state = match sibling {
                    Some(state) if same(&state) => state,
                    Some(mut state) => {
                        state.repo = repo;
                        // The old folder's status stays on screen, dimmed and not acted on,
                        // until the refresh below reads the new one: the right panel and the
                        // WIP row never blank during a worktree switch.
                        state.status_stale = state.status.is_some();
                        state.in_progress = None;
                        // A read of the old folder still under way is dropped when it ends:
                        // counted as running, it would keep the new folder from being read.
                        state.refreshing = false;
                        state.loading_page = false;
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
                // A worktree switch is over once the refresh below has drawn it.
                self.switch_opened(true);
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
                self.switch_opened(false);
                // Not there at all (git never ran): offer to forget it if it is a recent one.
                let gone = matches!(e, GitError::Other(_))
                    && app_state::settings(cx).recent.contains(&path);
                self.missing_recent = gone.then(|| path.clone());
                // A tab the app opened for a folder, not a folder just picked in it.
                if !focus_existing && self.repo.is_none() {
                    self.unopened = Some(path.clone());
                    cx.emit(TabEvent::Changed);
                }
                self.open_error = Some(match e {
                    GitError::Failed { stderr, .. } => format!("{}: {stderr}", path.display()),
                    other => other.to_string(),
                });
            }
        }
        cx.notify();
    }

    /// Re-reads status, refs and the first graph page off the UI thread.
    pub(in crate::ui::tab) fn refresh(&mut self, cx: &mut Context<Self>) {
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
            // `.gitattributes` (for LFS) is read off the UI thread, alongside git.
            let attrs = cx.background_spawn({
                let file = refreshed_root.join(".gitattributes");
                async move { std::fs::read_to_string(file).unwrap_or_default() }
            });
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
                    let extras = worktrees::read_extras(repo, &st, attrs).await;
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
                    // A full first page means more to come: the whole history is counted
                    // for the scrollbar after the page is on screen (`count_history`), never
                    // before: on a large repository the count alone took seconds to open.
                    let total = listed == PAGE;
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
                    config.urls,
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
                let mut merge = None;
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
                            (
                                state.github_repo,
                                state.forge,
                                state.remote_forges,
                                state.remote_urls,
                            ) = github;
                            read_accounts = app_state::accounts_unasked(&state.forge, cx);
                            let keep = state.selected_commit().map(|c| c.id.clone());
                            state.status = Some(status);
                            state.status_stale = false;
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
                            let was_paused = state.in_progress.is_some();
                            history.apply(state);
                            if !was_paused && state.in_progress.is_some() {
                                this.op_started = true;
                            }
                            extras.apply(state);
                            // Another tab may have pinned or unpinned a branch.
                            state.pinned_branch =
                                app_state::settings(cx).repo(&state.repo.root).pinned_branch;
                            // The fresh page is merged with the loaded rows off the UI
                            // thread; the rows stay on screen and the refresh counts as
                            // running until the merge is put in place.
                            let snap = state.graph_snapshot(state.pinned_tip());
                            merge = Some((snap, commits, listed, total, keep));
                            state.refreshing = true;
                            state.error = None;
                        }
                        Err(e) => state.error = Some(e.to_string()),
                    }
                }
                let merging = merge.is_some();
                if let Some((snap, commits, listed, total, keep)) = merge {
                    this.merge_graph(snap, commits, listed, total, keep, cx);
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
                if !merging {
                    this.refresh_ended(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Merges a refresh's first page into the loaded graph off the UI thread
    /// (`repo_view::merge_page`), then puts it in place and selects again what was selected.
    fn merge_graph(
        &mut self,
        snap: crate::app::repo_view::GraphSnapshot,
        commits: Vec<crate::git::log::Commit>,
        listed: usize,
        count: bool,
        keep: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let root = self.root();
        cx.spawn(async move |this, cx| {
            let graph = cx
                .background_spawn(async move {
                    crate::app::repo_view::merge_page(&snap, commits, listed)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.root() != root {
                    return;
                }
                let wip_chosen = this.wip_chosen;
                let diff_open = this.diff_open.is_some();
                let mut show_head = None;
                if let Some(state) = this.repo.as_mut() {
                    state.refreshing = false;
                    state.take_graph(graph);
                    if !count {
                        state.total = None;
                    }
                    // A selected commit still in the graph stays selected (and the list keeps
                    // its scroll); one gone after a switch gives way to the new HEAD, scrolled
                    // into view.
                    let mut lost = false;
                    if let Some(id) = keep {
                        match state.commits.iter().position(|c| c.id == id) {
                            Some(i) => state.selection = Selection::Commit(i),
                            None => lost = true,
                        }
                    }
                    if lost {
                        show_head = state
                            .status
                            .as_ref()
                            .and_then(|s| s.branch.oid.clone())
                            .and_then(|id| state.commits.iter().position(|c| c.id == id));
                    }
                    // The working tree is shown only when picked and still in flight;
                    // otherwise the checked-out commit.
                    // An open working-tree diff stays open across a switch: the selection
                    // moves only when nothing is open in the centre.
                    if matches!(state.selection, Selection::WorkingTree)
                        && (!wip_chosen || state.wip_hidden())
                        && !diff_open
                        // While git has paused an operation the working tree stays shown: its
                        // conflicts and Continue / Abort are in the right panel.
                        && state.in_progress.is_none()
                    {
                        show_head = state
                            .status
                            .as_ref()
                            .and_then(|s| s.branch.oid.clone())
                            .and_then(|id| state.commits.iter().position(|c| c.id == id));
                    }
                }
                // An operation that has just stopped shows the working copy, where its
                // conflicts and Continue / Abort are.
                if std::mem::take(&mut this.op_started)
                    && this.repo.as_ref().is_some_and(|s| s.in_progress.is_some())
                {
                    show_head = None;
                    this.select(Selection::WorkingTree, cx);
                    this.graph_scroll.scroll_to_item(0, ScrollStrategy::Nearest);
                }
                if let Some(i) = show_head {
                    if let Some(state) = this.repo.as_ref() {
                        let at = (i + 1).saturating_sub(state.wip_offset());
                        this.graph_scroll
                            .scroll_to_item(at, ScrollStrategy::Nearest);
                    }
                    this.select(Selection::Commit(i), cx);
                }
                if count {
                    this.count_history(cx);
                }
                this.refresh_ended(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Counts the whole history for the graph's scrollbar once its first page is on screen
    /// (git is awaited; the old count stays until the new one arrives).
    fn count_history(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        let stashes = state.stashes.clone();
        let mut walk = state.walk.clone();
        walk.private_refs = self.settings.show_private_refs;
        cx.spawn(async move |this, cx| {
            let total = repo.graph_total(&walk, &stashes).await.ok();
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.repo.as_mut()
                    && state.repo.root == repo.root
                    && state.more
                {
                    state.total = total;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// What follows every refresh once its graph is in place.
    fn refresh_ended(&mut self, cx: &mut Context<Self>) {
        self.read_signatures(cx);
        if !self.refresh_pending {
            self.activity_on_screen(cx);
        }
        if std::mem::take(&mut self.refresh_pending) {
            self.refresh(cx);
        }
    }

    /// Changes the selected row: closes any open diff and loads the commit's files.
    pub(in crate::ui::tab) fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        self.close_diff(cx);
        self.close_conflict(cx);
        self.wip_chosen = matches!(selection, Selection::WorkingTree);
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        state.selection = selection;
        state.compare = None;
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
            // The message first and on its own: it is quick, and a commit with many files
            // must not hold its description back until the file list is read.
            let message = {
                let (repo, id) = (repo.clone(), id.clone());
                async move { repo.commit_message(&id).await }.await
            };
            let still = this
                .update(cx, |this, cx| {
                    let Some(state) = this.repo.as_mut() else {
                        return false;
                    };
                    if !state.selected_commit().is_some_and(|c| c.id == id) {
                        return false;
                    }
                    if let Ok(m) = message {
                        let wanted = crate::git::trailers::co_authors(&m)
                            .into_iter()
                            // No commit: its GitHub author is the primary author, not this one.
                            .map(|c| (c.email, String::new()))
                            .collect();
                        state.commit_message = Some((id.clone(), m));
                        this.request_avatars(wanted, cx);
                    }
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !still {
                return;
            }
            let (files, sigs) = {
                let id = id.clone();
                async move {
                    (
                        repo.commit_files(&id).await,
                        repo.signatures(std::slice::from_ref(&id)).await,
                    )
                }
                .await
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.repo.as_mut()
                    && state.selected_commit().is_some_and(|c| c.id == id)
                {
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
    pub(in crate::ui::tab) fn speed_up_history(&mut self, cx: &mut Context<Self>) {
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

    /// Shows one file's diff in place of the graph.
    pub(in crate::ui::tab) fn open_diff(&mut self, source: PatchSource, cx: &mut Context<Self>) {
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
        self.text_pick = None;
        if !reload {
            self.diff_patch = None;
            self.diff_rows = None;
            self.diff_shown = None;
            self.diff_scroll = UniformListScrollHandle::new();
            self.diff_wrap.new_file();
        }
        let ws = self.diff_ws();
        let unit = self.diff_words;
        let started = std::time::Instant::now();
        self._diff_task = Some(cx.spawn(async move |this, cx| {
            // Both sides of the whole file, for syntax colours (decisions/syntax-colours.md, D2),
            // are read while the patch is: three git processes at once, not one after another.
            let sides = Self::read_colour_sides(&repo, &source, cx);
            let read = repo.patch_with_context(&source, context, ws).await;
            // The reads are awaited (no thread waits on git); parsing a large patch and laying
            // out its rows is real work, so that alone runs on the background pool.
            let patch = match read {
                Err(e) => Err(e),
                Ok(text) => Ok(cx
                    .background_spawn(async move {
                        let fp = crate::git::patch::FilePatch::parse(&text);
                        let rows = (!reload)
                            .then(|| fp.as_ref().ok().map(|p| DiffRows::build(p, unit, None)))
                            .flatten();
                        (text, fp, rows)
                    })
                    .await),
            };
            let shown = patch.as_ref().ok().and_then(|(_, fp, _)| fp.as_ref().ok().cloned());
            // The words show as soon as the patch is read; their colours follow. A reload keeps
            // the coloured rows it already shows until the new ones are ready.
            let patch = match (reload, patch) {
                (false, patch) => {
                    let _ = this.update(cx, |this, cx| this.show_patch(&source, patch, cx));
                    tracing::debug!(target: "git_eze::timing", "diff ready in {:?}", started.elapsed());
                    None
                }
                (true, patch) => Some(patch),
            };
            let coloured = match shown {
                None => None,
                Some(fp) => {
                    let (old, new) = sides.await;
                    let path = source.path().to_string();
                    let plain = reload;
                    cx.background_spawn(async move {
                        let colours = Colours::build(&path, &fp, old.text().as_deref(), new.text().as_deref())
                            .map(std::sync::Arc::new);
                        (plain || colours.is_some())
                            .then(|| (DiffRows::build(&fp, unit, colours.as_deref()), colours))
                    })
                    .await
                }
            };
            let _ = this.update(cx, |this, cx| {
                if this.diff_open.as_ref() != Some(&source) {
                    return; // Another file was opened meanwhile.
                }
                if let Some(patch) = patch {
                    this.show_patch(&source, patch, cx);
                }
                if let Some((rows, colours)) = coloured {
                    this.diff_colours = colours;
                    this.diff_rows = Some(std::rc::Rc::new(rows));
                    if this.diff_words != unit {
                        this.set_word_highlight(this.diff_words, cx);
                    }
                    this.update_diff_find(cx);
                }
                tracing::debug!(target: "git_eze::timing", "diff coloured in {:?}", started.elapsed());
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Starts reading both whole versions of `source`'s file at once, for its syntax colours.
    /// Git's sides are awaited; a working-tree side is only named here and read off the UI
    /// thread, with the colouring.
    fn read_colour_sides(
        repo: &Repo,
        source: &PatchSource,
        cx: &mut AsyncApp,
    ) -> Task<(ColourSide, ColourSide)> {
        if !crate::app::syntax::known(source.path()) {
            return Task::ready((ColourSide::None, ColourSide::None));
        }
        let (old, new) = source.sides();
        let repo = repo.clone();
        cx.spawn(async move |_| {
            let one = async |side: Side| match side {
                Side::WorkTree(p) => ColourSide::Disk(repo.root.join(p)),
                side => repo
                    .side_text(&side, crate::app::syntax::MAX_BYTES as u64)
                    .await
                    .map_or(ColourSide::None, ColourSide::Text),
            };
            smol::future::zip(one(old), one(new)).await
        })
    }

    /// Puts a patch just read on screen, uncoloured (`rows` is `None` on a reload, whose rows
    /// come coloured).
    fn show_patch(&mut self, source: &PatchSource, patch: ReadPatch, cx: &mut Context<Self>) {
        use crate::git::patch::PatchError;
        if self.diff_open.as_ref() != Some(source) {
            return; // Another file was opened meanwhile.
        }
        self.diff_loading = false;
        self.diff_colours = None;
        match patch {
            Ok((text, fp, rows)) => {
                let binary = matches!(fp, Err(PatchError::Binary));
                self.load_diff_extra(source, &text, binary, cx);
                match fp {
                    Ok(fp) => {
                        // Hunk and line staging need git's own hunks, not the whole file.
                        self.diff_patch = (!self.whole_file).then(|| fp.clone());
                        self.diff_shown = Some(std::rc::Rc::new(fp));
                        self.diff_rows = rows.map(std::rc::Rc::new);
                    }
                    // Nothing to draw: a binary file, a mode change, an empty file.
                    Err(PatchError::Empty | PatchError::Binary) => {
                        self.diff_patch = None;
                        self.diff_shown = None;
                        self.diff_rows = None;
                    }
                    Err(e) => self.diff_error = Some(e.to_string()),
                }
                self.update_diff_find(cx);
            }
            Err(e) => self.diff_error = Some(e.to_string()),
        }
        cx.notify();
    }
}

/// A patch as read: git's text, the parsed file, and its uncoloured rows.
type ReadPatch = Result<
    (
        String,
        Result<crate::git::patch::FilePatch, crate::git::patch::PatchError>,
        Option<DiffRows>,
    ),
    crate::git::GitError,
>;

/// One whole version of a file, for its colours.
enum ColourSide {
    None,
    Text(String),
    /// In the working tree: read off the UI thread.
    Disk(PathBuf),
}

impl ColourSide {
    fn text(self) -> Option<String> {
        match self {
            ColourSide::None => None,
            ColourSide::Text(t) => Some(t),
            ColourSide::Disk(p) => {
                crate::git::blob::worktree_text(&p, crate::app::syntax::MAX_BYTES as u64)
            }
        }
    }
}
