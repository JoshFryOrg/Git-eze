//! Moving a tab between windows: what it shows and what is typed in it goes along. The tab is
//! built anew in the other window, as text boxes and their listeners belong to one window.

use super::*;

/// What a tab takes with it to another window.
pub struct Moved {
    state: Option<RepoState>,
    unopened: Option<PathBuf>,
    log: CommandLog,
    avatars: Avatars,
    summary: String,
    description: String,
    amend: bool,
    stash_mode: bool,
    skip_hooks: bool,
    marked: Vec<String>,
    side_filter: String,
    message_edits: Vec<[String; 4]>,
    terminal: Option<terminal::MovedTerminal>,
}

impl Tab {
    /// The commit message's first line, as an input (UI tests).
    #[cfg(test)]
    pub(crate) fn commit_summary_input(&self) -> Entity<gpui_kit::component::input::InputState> {
        self.commit_box.summary.clone()
    }

    /// Takes everything out of this tab, which closes next.
    pub(crate) fn hand_over(&mut self, cx: &mut Context<Self>) -> Moved {
        // Let go of the shared repository here: closing finds no repository to let go of.
        if let Some(root) = self.root() {
            app_state::release_repo(&root, self.id, cx);
        }
        Moved {
            state: self.repo.take(),
            unopened: self.unopened.take(),
            log: self.log.clone(),
            avatars: std::mem::take(&mut self.avatars),
            summary: self.commit_box.summary.read(cx).value().to_string(),
            description: self.commit_box.description.read(cx).value().to_string(),
            amend: self.commit_box.amend,
            stash_mode: self.commit_box.stash_mode,
            skip_hooks: self.commit_box.skip_hooks,
            marked: std::mem::take(&mut self.marked),
            message_edits: self.message_edits_typed(cx),
            side_filter: self.side_filter.input.read(cx).value().to_string(),
            terminal: self.hand_over_terminal(),
        }
    }

    /// Shows what another window's tab handed over, at once; a refresh then catches up.
    pub(crate) fn receive(&mut self, moved: Moved, window: &mut Window, cx: &mut Context<Self>) {
        self.log = moved.log;
        self.avatars = moved.avatars;
        self.receive_terminal(moved.terminal, window, cx);
        self.commit_box.amend = moved.amend;
        self.commit_box.stash_mode = moved.stash_mode;
        self.commit_box.skip_hooks = moved.skip_hooks;
        self.commit_box
            .summary
            .update(cx, |i, cx| i.set_value(moved.summary, window, cx));
        self.commit_box
            .description
            .update(cx, |i, cx| i.set_value(moved.description, window, cx));
        self.receive_message_edits(moved.message_edits, window, cx);
        self.side_filter
            .input
            .update(cx, |i, cx| i.set_value(moved.side_filter, window, cx));
        let Some(mut state) = moved.state else {
            if let Some(folder) = moved.unopened {
                self.open_with(folder, false, cx);
            }
            return;
        };
        // Reads the old tab had under way end with it.
        state.refreshing = false;
        state.loading_page = false;
        let (repo, path) = (state.repo.clone(), state.repo.root.clone());
        self.repo = Some(state);
        // The box was filled above: with what was typed, not with what was kept.
        self.draft_root = Some(path.clone());
        self.opened(path, false, Ok(repo), cx);
        self.marked = moved.marked;
        self.load_picked(cx);
    }
}
