//! The tab's key actions: which actions it binds, and the selection and refresh handlers.

use super::*;

impl Tab {
    pub(super) fn on_refresh(&mut self, _: &Refresh, _: &mut Window, cx: &mut Context<Self>) {
        self.refresh(cx);
    }

    pub(super) fn on_toggle_log(&mut self, _: &ToggleLog, _: &mut Window, cx: &mut Context<Self>) {
        self.show_log = !self.show_log;
        cx.notify();
    }

    pub(super) fn on_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        self.step(1, cx);
    }

    pub(super) fn on_prev(&mut self, _: &SelectPrev, _: &mut Window, cx: &mut Context<Self>) {
        self.step(-1, cx);
    }

    pub(super) fn on_grow_next(
        &mut self,
        _: &GrowPickNext,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.grow_pick(1, cx);
    }

    pub(super) fn on_grow_prev(
        &mut self,
        _: &GrowPickPrev,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.grow_pick(-1, cx);
    }

    /// Escape in the graph: clears the picked commits; with none picked it passes the key on.
    pub(super) fn on_clear_picks(
        &mut self,
        _: &ClearPicks,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.marked.is_empty() {
            cx.propagate();
            return;
        }
        self.marked.clear();
        self.pick_anchor = None;
        self.load_picked(cx);
        cx.notify();
    }

    /// Shift+Up/Down: moves the selection and picks the run from where the run started, the same
    /// commits a Shift+click there would pick.
    pub(super) fn grow_pick(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let Selection::Commit(from) = state.selection else {
            return self.step(delta, cx);
        };
        let anchor = self.pick_anchor.unwrap_or(from);
        self.step(delta, cx);
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if let Selection::Commit(to) = state.selection {
            self.marked = crate::app::picked::run_between(anchor, to, &state.commits);
            self.pick_anchor = Some(anchor);
            // The files across the run follow the keys, as they follow a Shift+click.
            self.load_picked(cx);
            cx.notify();
        }
    }

    pub(super) fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.pick_anchor = None;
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

    /// The tab's key context and every action it handles.
    pub(super) fn bind_tab_actions(
        &self,
        d: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        d.key_context("Tab")
            .on_action(cx.listener(Self::on_open))
            .on_action(cx.listener(Self::on_refresh))
            .on_action(cx.listener(Self::on_toggle_log))
            .on_action(cx.listener(Self::on_toggle_timeline))
            .on_action(cx.listener(Self::on_toggle_terminal))
            .on_action(cx.listener(Self::on_leave_terminal))
            .on_action(cx.listener(Self::on_stop_autoscroll))
            .on_action(cx.listener(Self::on_commit))
            .on_action(cx.listener(Self::on_stage_and_commit))
            .on_action(cx.listener(Self::on_ai_commit_message))
            .on_action(cx.listener(Self::on_ai_review))
            .on_action(cx.listener(Self::on_ai_split_commits))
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
            .on_action(cx.listener(|this, _: &SetAlias, w, cx| this.ask_alias(w, cx)))
            .on_action(cx.listener(|this, _: &SwitchRepo, w, cx| {
                this.open_palette(tools::PaletteKind::Repos, w, cx)
            }))
            .on_action(cx.listener(|this, _: &ShortcutSheet, w, cx| this.toggle_sheet(w, cx)))
            .on_action(cx.listener(|this, _: &GoBack, _, cx| this.go(false, cx)))
            .on_action(cx.listener(|this, _: &GoForward, _, cx| this.go(true, cx)))
            .on_action(cx.listener(|this, _: &FocusGraph, w, cx| this.focus_pane(0, w, cx)))
            .on_action(cx.listener(|this, _: &FocusFiles, w, cx| this.focus_pane(1, w, cx)))
            .on_action(cx.listener(|this, _: &FilterBranches, w, cx| this.focus_side_filter(w, cx)))
            .on_action(cx.listener(|this, _: &EditCommitMessage, w, cx| {
                let commit = this.repo.as_ref().and_then(|s| s.selected_commit());
                if let Some(id) = commit.map(|c| c.id.clone()) {
                    this.edit_commit_message(id, w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &SortFiles, _, cx| this.toggle_file_sort(cx)))
            .on_action(cx.listener(|this, _: &ForkRepo, w, cx| this.ask_fork(w, cx)))
            .on_action(cx.listener(|this, _: &FocusDiff, w, cx| this.focus_pane(2, w, cx)))
            .on_action(cx.listener(|this, _: &FileNext, w, cx| this.step_file(1, w, cx)))
            .on_action(cx.listener(|this, _: &FilePrev, w, cx| this.step_file(-1, w, cx)))
            .on_action(cx.listener(|this, _: &OpenFile, w, cx| this.step_file(0, w, cx)))
            .on_action(cx.listener(|this, _: &CloseDiff, w, cx| {
                this.close_diff(cx);
                window_focus(w, &this.graph_focus, cx);
            }))
            .on_action(cx.listener(|this, _: &FindInDiff, w, cx| this.open_diff_find(w, cx)))
            .on_action(cx.listener(Self::on_edit_file))
            .on_action(cx.listener(Self::on_open_in_editor))
            .on_action(cx.listener(|this, _: &NextHunk, _, cx| this.step_hunk(true, cx)))
            .on_action(cx.listener(|this, _: &PrevHunk, _, cx| this.step_hunk(false, cx)))
            .on_action(cx.listener(|this, _: &CopyDiffLines, w, cx| {
                // Text selected outside the diff (the commit message) is copied by the kit.
                if gpui_kit::base::TextSelection::has_selection(w, cx) {
                    cx.propagate()
                } else {
                    this.copy_diff_lines(cx)
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleIgnoreWhitespace, _, cx| {
                this.toggle_ignore_whitespace(cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleWholeFile, _, cx| this.toggle_whole_file(cx)))
            .on_action(cx.listener(|this, _: &ToggleRendered, _, cx| this.toggle_rendered(cx)))
            .on_action(
                cx.listener(|this, _: &CycleWordHighlight, _, cx| this.cycle_word_highlight(cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleWrap, _, cx| this.toggle_wrap(cx)))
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
            .map(|d| self.bind_repo_actions(d, cx))
    }

    /// The actions that work on the open repository.
    pub(super) fn bind_repo_actions(
        &self,
        d: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        d.on_action(cx.listener(|this, _: &Fetch, w, cx| {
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
        .on_action(cx.listener(|this, _: &AddRemote, w, cx| {
            if this.can_act() {
                this.ask_add_remote(w, cx)
            }
        }))
        .on_action(cx.listener(|this, _: &RemoveRemote, w, cx| {
            if this.can_act() {
                this.ask_remove_remote(w, cx)
            }
        }))
        .on_action(cx.listener(|this, _: &SwitchBranch, w, cx| {
            if this.repo.is_some() {
                this.open_palette(tools::PaletteKind::Branches, w, cx)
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
        .on_action(cx.listener(|this, _: &ToggleFirstParent, _, cx| this.toggle_first_parent(cx)))
        .on_action(cx.listener(|this, _: &ToggleMergesOnly, _, cx| this.toggle_merges_only(cx)))
        .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
        .on_action(
            cx.listener(|this, _: &CollapseSections, _, cx| this.set_all_sections(false, cx)),
        )
        .on_action(cx.listener(|this, _: &ExpandSections, _, cx| this.set_all_sections(true, cx)))
        .on_action(cx.listener(|this, _: &CollapseFolders, _, cx| this.set_all_folders(false, cx)))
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
        .on_action(cx.listener(|this, _: &PrTabConversation, _, cx| {
            this.set_pr_tab(github::PrTab::Conversation, cx)
        }))
        .on_action(
            cx.listener(|this, _: &PrTabCommits, _, cx| {
                this.set_pr_tab(github::PrTab::Commits, cx)
            }),
        )
        .on_action(
            cx.listener(|this, _: &PrTabFiles, _, cx| this.set_pr_tab(github::PrTab::Files, cx)),
        )
        .on_action(
            cx.listener(|this, _: &PrTabChecks, _, cx| this.set_pr_tab(github::PrTab::Checks, cx)),
        )
        .on_action(cx.listener(|this, _: &IssueFilterOpen, _, cx| {
            this.set_issue_filter(crate::app::github_state::IssueFilter::Open, cx)
        }))
        .on_action(cx.listener(|this, _: &IssueFilterClosed, _, cx| {
            this.set_issue_filter(crate::app::github_state::IssueFilter::Closed, cx)
        }))
        .on_action(cx.listener(|this, _: &IssueFilterMine, _, cx| {
            this.set_issue_filter(crate::app::github_state::IssueFilter::Mine, cx)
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
        .on_action(cx.listener(|this, _: &StageSelectedLines, w, cx| this.stage_selection(w, cx)))
        .on_action(
            cx.listener(|this, _: &SelectLineDown, _, cx| this.step_line_selection(true, cx)),
        )
        .on_action(cx.listener(|this, _: &SelectLineUp, _, cx| this.step_line_selection(false, cx)))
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
        .on_action(cx.listener(|this, _: &WhatHappened, w, cx| this.what_happened_in_diff(w, cx)))
        .on_action(
            cx.listener(|this, _: &CommentOnLine, w, cx| this.comment_on_lines(false, w, cx)),
        )
        .on_action(cx.listener(|this, _: &SuggestChange, w, cx| this.comment_on_lines(true, w, cx)))
        .on_action(cx.listener(|this, _: &ShowNotices, w, cx| this.open_notices(w, cx)))
        .on_action(cx.listener(|this, _: &ChooseFolders, w, cx| this.open_sparse(w, cx)))
        .on_action(cx.listener(|this, _: &MakeFaster, w, cx| this.open_tunes(w, cx)))
        .on_action(cx.listener(|this, _: &SetUpSigning, w, cx| this.open_signing(w, cx)))
        .on_action(cx.listener(|this, _: &StartRun, w, cx| this.open_start_run(None, w, cx)))
        .on_action(cx.listener(|this, _: &OpenFlows, w, cx| this.open_flows(w, cx)))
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
    }
}
