//! Every action the app offers, with its shortcuts: one table that binds the keys, fills the
//! command palette and the shortcut sheet, so the three never disagree.

use gpui_kit::*;

use super::strings as s;

/// The platform's main shortcut modifier.
#[cfg(target_os = "macos")]
macro_rules! MOD {
    () => {
        "cmd"
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! MOD {
    () => {
        "ctrl"
    };
}

actions!(
    git_eze,
    [
        OpenRepo,
        Refresh,
        ToggleLog,
        ToggleTimeline,
        ToggleTerminal,
        LeaveTerminal,
        SelectNext,
        SelectPrev,
        GrowPickNext,
        GrowPickPrev,
        ClearPicks,
        SearchBoxNext,
        SearchBoxPrev,
        StopAutoScroll,
        CommitStaged,
        StageAllAndCommit,
        AiCommitMessage,
        AiReview,
        AiSplitCommits,
        AiExplainCommit,
        AiReleaseNotes,
        AiAcceptMessage,
        AiDiscardMessage,
        StageAll,
        UnstageAll,
        Undo,
        Redo,
        OpenSearch,
        SearchNext,
        SearchPrev,
        CloseSearch,
        NewTab,
        CloseTab,
        ReopenTab,
        NextTab,
        PrevTab,
        NewWindow,
        Quit,
        MoveTabToNewWindow,
        SwitchRepo,
        SetAlias,
        NewRepo,
        CommandPalette,
        ShortcutSheet,
        GoBack,
        GoForward,
        FocusGraph,
        FocusFiles,
        FocusDiff,
        FilterBranches,
        CloseSideFilter,
        EditCommitMessage,
        CancelCommitMessage,
        SortFiles,
        ForkRepo,
        FileNext,
        FilePrev,
        OpenFile,
        CloseDiff,
        FindInDiff,
        NextHunk,
        PrevHunk,
        ToggleIgnoreWhitespace,
        CopyDiffLines,
        ToggleWholeFile,
        ToggleRendered,
        CycleWordHighlight,
        ToggleWrap,
        EditFile,
        SaveFile,
        BackToDiff,
        OpenInEditor,
        OpenSettings,
        SettingsSearch,
        SettingsNextGroup,
        SettingsPrevGroup,
        OpenUpdates,
        ShowWelcome,
        SwitchAccount,
        SignIn,
        ToggleTheme,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        Fetch,
        Pull,
        Push,
        NewBranch,
        AddRemote,
        RemoveRemote,
        SwitchBranch,
        Stash,
        PopStash,
        ToggleFirstParent,
        ToggleMergesOnly,
        CollapseSections,
        ToggleSidebar,
        ExpandSections,
        CollapseFolders,
        ExpandFolders,
        PrFilterAssigned,
        PrFilterReviewRequested,
        PrFilterAll,
        PrTabConversation,
        PrTabCommits,
        PrTabFiles,
        PrTabChecks,
        SendComment,
        IssueFilterOpen,
        IssueFilterClosed,
        IssueFilterMine,
        OpenResolver,
        ContinueOperation,
        AbortOperation,
        StageSelectedLines,
        SelectLineDown,
        SelectLineUp,
        PickCommitType,
        InsertIssueKey,
        UseCommitTemplate,
        SwitchView,
        SaveView,
        WhatHappened,
        CommentOnLine,
        SuggestChange,
        ShowNotices,
        ChooseFolders,
        MakeFaster,
        SetUpSigning,
        OpenWorkspaces,
        StartRun,
        OpenFlows,
        SaveWorkspace,
        BisectGood,
        BisectBad,
        BisectSkip,
        BisectRun,
        BisectStop,
    ]
);

/// One action: what the palette and the sheet call it, its keys (none is fine: it is still in
/// the palette) and the key context it is bound in.
pub struct Command {
    /// A stable kebab-case name (CLI plan phase 5): never changes when the label or keys do; the
    /// `ids_are_stable` test holds the list.
    pub id: &'static str,
    pub label: &'static str,
    pub keys: &'static [&'static str],
    pub context: Option<&'static str>,
    pub action: fn() -> Box<dyn Action>,
    /// The heading the shortcut sheet lists it under.
    pub area: Area,
}

// The headings and the command-line equivalents live beside the table; `commands()` below stays
// the one source of commands.
mod area;
mod cli;
pub use area::{Area, area_of, by_area};
pub use cli::{Cli, cli};

macro_rules! cmd {
    ($id:expr, $label:expr, $action:ident, [$($k:expr),*], $ctx:expr) => {
        Command {
            id: $id,
            label: $label,
            keys: &[$($k),*],
            context: $ctx,
            action: || Box::new($action),
            area: area_of($id),
        }
    };
}

/// Every command, in the order the shortcut sheet lists them.
pub fn commands() -> Vec<Command> {
    const G: Option<&str> = Some("Graph");
    const F: Option<&str> = Some("Files");
    const D: Option<&str> = Some("Diff");
    vec![
        cmd!(
            "command-palette",
            s::CMD_PALETTE.get(),
            CommandPalette,
            [concat!(MOD!(), "-shift-p"), concat!(MOD!(), "-p")],
            None
        ),
        cmd!(
            "shortcut-sheet",
            s::CMD_SHORTCUTS.get(),
            ShortcutSheet,
            ["f1", concat!(MOD!(), "-/")],
            None
        ),
        cmd!(
            "open-repo",
            s::OPEN_REPO.get(),
            OpenRepo,
            [concat!(MOD!(), "-o")],
            None
        ),
        cmd!(
            "switch-repo",
            s::CMD_SWITCH_REPO.get(),
            SwitchRepo,
            [concat!(MOD!(), "-shift-o")],
            None
        ),
        cmd!("new-repo", s::NEW_REPO_MENU.get(), NewRepo, [], None),
        cmd!("set-alias", s::ALIAS_MENU.get(), SetAlias, [], None),
        cmd!(
            "new-tab",
            s::CMD_NEW_TAB.get(),
            NewTab,
            [concat!(MOD!(), "-t")],
            None
        ),
        cmd!(
            "close-tab",
            s::CMD_CLOSE_TAB.get(),
            CloseTab,
            [concat!(MOD!(), "-w")],
            None
        ),
        cmd!(
            "reopen-tab",
            s::CMD_REOPEN_TAB.get(),
            ReopenTab,
            [concat!(MOD!(), "-shift-t")],
            None
        ),
        cmd!(
            "next-tab",
            s::CMD_NEXT_TAB.get(),
            NextTab,
            ["ctrl-tab"],
            None
        ),
        cmd!(
            "prev-tab",
            s::CMD_PREV_TAB.get(),
            PrevTab,
            ["ctrl-shift-tab"],
            None
        ),
        cmd!(
            "new-window",
            s::CMD_NEW_WINDOW.get(),
            NewWindow,
            [concat!(MOD!(), "-shift-n")],
            None
        ),
        cmd!(
            "quit",
            s::CMD_QUIT.get(),
            Quit,
            [concat!(MOD!(), "-q")],
            None
        ),
        cmd!(
            "move-tab-to-new-window",
            s::TAB_MOVE_NEW_WINDOW.get(),
            MoveTabToNewWindow,
            [],
            None
        ),
        cmd!(
            "refresh",
            s::REFRESH.get(),
            Refresh,
            ["f5", concat!(MOD!(), "-r")],
            None
        ),
        cmd!(
            "toggle-log",
            s::CMD_TOGGLE_LOG.get(),
            ToggleLog,
            [concat!(MOD!(), "-`")],
            None
        ),
        cmd!(
            "toggle-timeline",
            s::CMD_TOGGLE_TIMELINE.get(),
            ToggleTimeline,
            [],
            None
        ),
        // The key left of 1, under Escape: Ctrl+Shift with it, beside the command log's Ctrl.
        // Keyboards without that key have Alt+F12.
        cmd!(
            "toggle-terminal",
            s::CMD_TOGGLE_TERMINAL.get(),
            ToggleTerminal,
            ["ctrl-shift-`", "alt-f12"],
            None
        ),
        cmd!(
            "leave-terminal",
            s::CMD_LEAVE_TERMINAL.get(),
            LeaveTerminal,
            ["shift-escape"],
            Some("Terminal")
        ),
        cmd!(
            "open-settings",
            s::CMD_SETTINGS.get(),
            OpenSettings,
            [concat!(MOD!(), "-,")],
            None
        ),
        cmd!(
            "settings-search",
            s::CMD_SETTINGS_SEARCH.get(),
            SettingsSearch,
            [concat!(MOD!(), "-f")],
            Some("Settings")
        ),
        cmd!(
            "settings-next-group",
            s::CMD_SETTINGS_NEXT.get(),
            SettingsNextGroup,
            ["alt-down", "ctrl-pagedown"],
            Some("Settings")
        ),
        cmd!(
            "settings-prev-group",
            s::CMD_SETTINGS_PREV.get(),
            SettingsPrevGroup,
            ["alt-up", "ctrl-pageup"],
            Some("Settings")
        ),
        cmd!("open-updates", s::CMD_UPDATES.get(), OpenUpdates, [], None),
        cmd!(
            "show-welcome",
            s::CMD_SHOW_WELCOME.get(),
            ShowWelcome,
            [],
            None
        ),
        cmd!(
            "switch-account",
            s::CMD_SWITCH_ACCOUNT.get(),
            SwitchAccount,
            [],
            None
        ),
        cmd!("sign-in", s::CMD_SIGN_IN.get(), SignIn, [], None),
        cmd!(
            "toggle-theme",
            s::CMD_TOGGLE_THEME.get(),
            ToggleTheme,
            [],
            None
        ),
        cmd!(
            "zoom-in",
            s::CMD_ZOOM_IN.get(),
            ZoomIn,
            [concat!(MOD!(), "-="), concat!(MOD!(), "-shift-=")],
            None
        ),
        cmd!(
            "zoom-out",
            s::CMD_ZOOM_OUT.get(),
            ZoomOut,
            [concat!(MOD!(), "--"), concat!(MOD!(), "-_")],
            None
        ),
        cmd!(
            "zoom-reset",
            s::CMD_ZOOM_RESET.get(),
            ZoomReset,
            [concat!(MOD!(), "-0")],
            None
        ),
        cmd!(
            "focus-graph",
            s::CMD_FOCUS_GRAPH.get(),
            FocusGraph,
            [concat!(MOD!(), "-1")],
            None
        ),
        cmd!(
            "focus-files",
            s::CMD_FOCUS_FILES.get(),
            FocusFiles,
            [concat!(MOD!(), "-2")],
            None
        ),
        cmd!(
            "focus-diff",
            s::CMD_FOCUS_DIFF.get(),
            FocusDiff,
            [concat!(MOD!(), "-3")],
            None
        ),
        cmd!(
            "filter-branches",
            s::CMD_SIDE_FILTER.get(),
            FilterBranches,
            [concat!(MOD!(), "-alt-f")],
            None
        ),
        cmd!(
            "close-branch-filter",
            s::CMD_CLOSE_SIDE_FILTER.get(),
            CloseSideFilter,
            ["escape"],
            Some("SideFilter")
        ),
        cmd!(
            "edit-commit-message",
            s::CMD_EDIT_COMMIT_MESSAGE.get(),
            EditCommitMessage,
            ["f2"],
            None
        ),
        cmd!(
            "cancel-commit-message",
            s::CMD_CANCEL_COMMIT_MESSAGE.get(),
            CancelCommitMessage,
            ["escape"],
            Some("MessageEdit")
        ),
        cmd!("sort-files", s::CMD_SORT_FILES.get(), SortFiles, [], None),
        cmd!("fork-repo", s::FORK_MENU.get(), ForkRepo, [], None),
        cmd!("go-back", s::CMD_BACK.get(), GoBack, ["alt-left"], None),
        cmd!(
            "go-forward",
            s::CMD_FORWARD.get(),
            GoForward,
            ["alt-right"],
            None
        ),
        cmd!(
            "select-next",
            s::CMD_NEXT_COMMIT.get(),
            SelectNext,
            ["down", "j"],
            G
        ),
        cmd!(
            "select-prev",
            s::CMD_PREV_COMMIT.get(),
            SelectPrev,
            ["up", "k"],
            G
        ),
        cmd!(
            "grow-pick-next",
            s::CMD_GROW_PICK_NEXT.get(),
            GrowPickNext,
            ["shift-down", "shift-j"],
            G
        ),
        cmd!(
            "grow-pick-prev",
            s::CMD_GROW_PICK_PREV.get(),
            GrowPickPrev,
            ["shift-up", "shift-k"],
            G
        ),
        // Passes Escape on when nothing is picked, so "stop auto-scroll" still has it.
        cmd!(
            "clear-picks",
            s::CMD_CLEAR_PICKS.get(),
            ClearPicks,
            ["escape"],
            G
        ),
        cmd!(
            "file-next",
            s::CMD_NEXT_FILE.get(),
            FileNext,
            ["down", "j"],
            F
        ),
        cmd!(
            "file-prev",
            s::CMD_PREV_FILE.get(),
            FilePrev,
            ["up", "k"],
            F
        ),
        cmd!("open-file", s::CMD_OPEN_FILE.get(), OpenFile, ["enter"], F),
        cmd!(
            "close-diff",
            s::CMD_CLOSE_DIFF.get(),
            CloseDiff,
            ["escape"],
            D
        ),
        cmd!(
            "find-in-diff",
            s::CMD_FIND_IN_DIFF.get(),
            FindInDiff,
            [concat!(MOD!(), "-f")],
            D
        ),
        cmd!("next-hunk", s::CMD_NEXT_HUNK.get(), NextHunk, ["f7"], D),
        cmd!(
            "prev-hunk",
            s::CMD_PREV_HUNK.get(),
            PrevHunk,
            ["shift-f7"],
            D
        ),
        cmd!(
            "copy-diff-lines",
            s::CMD_COPY_DIFF_LINES.get(),
            CopyDiffLines,
            [concat!(MOD!(), "-c")],
            D
        ),
        cmd!(
            "toggle-ignore-whitespace",
            s::CMD_IGNORE_WHITESPACE.get(),
            ToggleIgnoreWhitespace,
            [],
            None
        ),
        cmd!(
            "toggle-whole-file",
            s::DIFF_WHOLE_FILE.get(),
            ToggleWholeFile,
            [],
            None
        ),
        cmd!(
            "toggle-rendered",
            s::CMD_RENDERED.get(),
            ToggleRendered,
            [],
            None
        ),
        cmd!(
            "toggle-wrap",
            s::CMD_WRAP_LINES.get(),
            ToggleWrap,
            ["alt-z"],
            None
        ),
        cmd!(
            "cycle-word-highlight",
            s::CMD_WORD_HIGHLIGHT.get(),
            CycleWordHighlight,
            [],
            None
        ),
        cmd!(
            "edit-file",
            s::CMD_EDIT_FILE.get(),
            EditFile,
            [concat!(MOD!(), "-e")],
            D
        ),
        cmd!(
            "save-file",
            s::CMD_SAVE_FILE.get(),
            SaveFile,
            [concat!(MOD!(), "-s")],
            Some("FileEditor")
        ),
        cmd!(
            "back-to-diff",
            s::CMD_BACK_TO_DIFF.get(),
            BackToDiff,
            [],
            Some("FileEditor")
        ),
        cmd!(
            "open-in-editor",
            s::CMD_OPEN_IN_EDITOR.get(),
            OpenInEditor,
            [],
            None
        ),
        cmd!(
            "open-search",
            s::CMD_SEARCH.get(),
            OpenSearch,
            [concat!(MOD!(), "-f")],
            None
        ),
        cmd!(
            "search-next",
            s::CMD_SEARCH_NEXT.get(),
            SearchNext,
            ["f3"],
            None
        ),
        cmd!(
            "search-prev",
            s::CMD_SEARCH_PREV.get(),
            SearchPrev,
            ["shift-f3"],
            None
        ),
        // In the box itself ("SearchBar > Input"), so they outrank the box's own Up and Down.
        cmd!(
            "search-box-next",
            s::CMD_SEARCH_BOX_NEXT.get(),
            SearchBoxNext,
            ["down"],
            Some("SearchBar > Input")
        ),
        cmd!(
            "search-box-prev",
            s::CMD_SEARCH_BOX_PREV.get(),
            SearchBoxPrev,
            ["up", "shift-enter"],
            Some("SearchBar > Input")
        ),
        cmd!(
            "close-search",
            s::CMD_CLOSE_SEARCH.get(),
            CloseSearch,
            ["escape"],
            Some("SearchBar")
        ),
        // In the window's context, not everywhere: a binding with no context outranks every deeper
        // one, so it took Escape from an open menu.
        cmd!(
            "stop-auto-scroll",
            s::CMD_STOP_AUTOSCROLL.get(),
            StopAutoScroll,
            ["escape"],
            Some("Tab")
        ),
        cmd!(
            "commit-staged",
            s::CMD_COMMIT.get(),
            CommitStaged,
            [concat!(MOD!(), "-enter")],
            None
        ),
        cmd!(
            "stage-all-and-commit",
            s::CMD_STAGE_AND_COMMIT.get(),
            StageAllAndCommit,
            [concat!(MOD!(), "-shift-enter")],
            None
        ),
        cmd!(
            "ai-commit-message",
            s::AI_MESSAGE.get(),
            AiCommitMessage,
            [concat!(MOD!(), "-alt-m")],
            None
        ),
        cmd!("ai-review", s::AI_REVIEW.get(), AiReview, [], None),
        cmd!(
            "ai-split-commits",
            s::SC_OPEN.get(),
            AiSplitCommits,
            [],
            None
        ),
        cmd!(
            "ai-explain-commit",
            s::AI_EXPLAIN_COMMIT.get(),
            AiExplainCommit,
            [],
            None
        ),
        cmd!(
            "ai-release-notes",
            s::AI_RELEASE_NOTES.get(),
            AiReleaseNotes,
            [],
            None
        ),
        cmd!(
            "ai-accept-message",
            s::AI_USE_MESSAGE.get(),
            AiAcceptMessage,
            [concat!(MOD!(), "-alt-enter")],
            None
        ),
        cmd!(
            "ai-discard-message",
            s::AI_DISCARD_MESSAGE.get(),
            AiDiscardMessage,
            [],
            None
        ),
        cmd!(
            "stage-all",
            s::STAGE_ALL.get(),
            StageAll,
            [concat!(MOD!(), "-shift-s")],
            None
        ),
        cmd!(
            "unstage-all",
            s::UNSTAGE_ALL.get(),
            UnstageAll,
            [concat!(MOD!(), "-shift-u")],
            None
        ),
        cmd!("undo", s::UNDO.get(), Undo, [concat!(MOD!(), "-z")], None),
        cmd!(
            "redo",
            s::REDO.get(),
            Redo,
            [concat!(MOD!(), "-shift-z"), concat!(MOD!(), "-y")],
            None
        ),
        cmd!("fetch", s::CMD_FETCH.get(), Fetch, [], None),
        cmd!("pull", s::CMD_PULL.get(), Pull, [], None),
        cmd!("push", s::CMD_PUSH.get(), Push, [], None),
        cmd!("new-branch", s::CMD_NEW_BRANCH.get(), NewBranch, [], None),
        cmd!("add-remote", s::CMD_ADD_REMOTE.get(), AddRemote, [], None),
        cmd!(
            "remove-remote",
            s::REMOVE_REMOTE_MENU.get(),
            RemoveRemote,
            [],
            None
        ),
        cmd!(
            "switch-branch",
            s::CMD_SWITCH_BRANCH.get(),
            SwitchBranch,
            [concat!(MOD!(), "-shift-b")],
            None
        ),
        cmd!("stash", s::STASH.get(), Stash, [], None),
        cmd!("pop-stash", s::POP.get(), PopStash, [], None),
        cmd!(
            "toggle-first-parent",
            s::WALK_FIRST_PARENT.get(),
            ToggleFirstParent,
            [],
            None
        ),
        cmd!(
            "toggle-merges-only",
            s::WALK_MERGES_ONLY.get(),
            ToggleMergesOnly,
            [],
            None
        ),
        cmd!(
            "toggle-sidebar",
            s::CMD_TOGGLE_SIDEBAR.get(),
            ToggleSidebar,
            [concat!(MOD!(), "-b")],
            None
        ),
        cmd!(
            "collapse-sections",
            s::CMD_COLLAPSE_SECTIONS.get(),
            CollapseSections,
            [],
            None
        ),
        cmd!(
            "expand-sections",
            s::CMD_EXPAND_SECTIONS.get(),
            ExpandSections,
            [],
            None
        ),
        cmd!(
            "collapse-folders",
            s::CMD_COLLAPSE_FOLDERS.get(),
            CollapseFolders,
            ["left"],
            F
        ),
        cmd!(
            "expand-folders",
            s::CMD_EXPAND_FOLDERS.get(),
            ExpandFolders,
            ["right"],
            F
        ),
        cmd!(
            "pr-filter-assigned",
            s::CMD_PR_ASSIGNED.get(),
            PrFilterAssigned,
            [],
            None
        ),
        cmd!(
            "pr-filter-review-requested",
            s::CMD_PR_REVIEW.get(),
            PrFilterReviewRequested,
            [],
            None
        ),
        cmd!("pr-filter-all", s::CMD_PR_ALL.get(), PrFilterAll, [], None),
        cmd!(
            "pr-tab-conversation",
            s::CMD_PR_TAB_CONVERSATION.get(),
            PrTabConversation,
            ["alt-1"],
            None
        ),
        cmd!(
            "pr-tab-commits",
            s::CMD_PR_TAB_COMMITS.get(),
            PrTabCommits,
            ["alt-2"],
            None
        ),
        cmd!(
            "pr-tab-files",
            s::CMD_PR_TAB_FILES.get(),
            PrTabFiles,
            ["alt-3"],
            None
        ),
        cmd!(
            "pr-tab-checks",
            s::CMD_PR_TAB_CHECKS.get(),
            PrTabChecks,
            ["alt-4"],
            None
        ),
        cmd!(
            "send-comment",
            s::CMD_SEND_COMMENT.get(),
            SendComment,
            [concat!(MOD!(), "-enter")],
            Some("CommentBox")
        ),
        cmd!(
            "issue-filter-open",
            s::CMD_ISSUE_OPEN.get(),
            IssueFilterOpen,
            [],
            None
        ),
        cmd!(
            "issue-filter-closed",
            s::CMD_ISSUE_CLOSED.get(),
            IssueFilterClosed,
            [],
            None
        ),
        cmd!(
            "issue-filter-mine",
            s::CMD_ISSUE_MINE.get(),
            IssueFilterMine,
            [],
            None
        ),
        cmd!(
            "open-resolver",
            s::CMD_OPEN_RESOLVER.get(),
            OpenResolver,
            [],
            None
        ),
        cmd!(
            "continue-operation",
            s::CMD_CONTINUE_OP.get(),
            ContinueOperation,
            [],
            None
        ),
        cmd!(
            "abort-operation",
            s::CMD_ABORT_OP.get(),
            AbortOperation,
            [],
            None
        ),
        cmd!(
            "stage-selected-lines",
            s::CMD_STAGE_LINES.get(),
            StageSelectedLines,
            ["s"],
            D
        ),
        cmd!(
            "select-line-down",
            s::CMD_SELECT_LINE_DOWN.get(),
            SelectLineDown,
            ["shift-down"],
            D
        ),
        cmd!(
            "select-line-up",
            s::CMD_SELECT_LINE_UP.get(),
            SelectLineUp,
            ["shift-up"],
            D
        ),
        cmd!(
            "pick-commit-type",
            s::CMD_PICK_COMMIT_TYPE.get(),
            PickCommitType,
            [concat!(MOD!(), "-alt-t")],
            None
        ),
        cmd!(
            "insert-issue-key",
            s::CMD_INSERT_ISSUE_KEY.get(),
            InsertIssueKey,
            [],
            None
        ),
        cmd!(
            "use-commit-template",
            s::CMD_USE_TEMPLATE.get(),
            UseCommitTemplate,
            [],
            None
        ),
        cmd!(
            "switch-view",
            s::CMD_SWITCH_VIEW.get(),
            SwitchView,
            [],
            None
        ),
        cmd!("save-view", s::CMD_SAVE_VIEW.get(), SaveView, [], None),
        cmd!(
            "bisect-good",
            s::CMD_BISECT_GOOD.get(),
            BisectGood,
            [],
            None
        ),
        cmd!("bisect-bad", s::CMD_BISECT_BAD.get(), BisectBad, [], None),
        cmd!(
            "bisect-skip",
            s::CMD_BISECT_SKIP.get(),
            BisectSkip,
            [],
            None
        ),
        cmd!("bisect-run", s::CMD_BISECT_RUN.get(), BisectRun, [], None),
        cmd!(
            "bisect-stop",
            s::CMD_BISECT_STOP.get(),
            BisectStop,
            [],
            None
        ),
        cmd!(
            "what-happened",
            s::CMD_WHAT_HAPPENED.get(),
            WhatHappened,
            ["alt-w"],
            D
        ),
        cmd!(
            "comment-on-line",
            s::CMD_COMMENT_ON_LINE.get(),
            CommentOnLine,
            ["alt-c"],
            D
        ),
        cmd!(
            "suggest-change",
            s::CMD_SUGGEST_CHANGE.get(),
            SuggestChange,
            ["alt-s"],
            D
        ),
        cmd!("show-notices", s::CMD_NOTICES.get(), ShowNotices, [], None),
        cmd!(
            "choose-folders",
            s::CMD_SPARSE.get(),
            ChooseFolders,
            [],
            None
        ),
        cmd!("make-faster", s::CMD_TUNES.get(), MakeFaster, [], None),
        cmd!(
            "set-up-signing",
            s::CMD_SIGNING.get(),
            SetUpSigning,
            [],
            None
        ),
        cmd!("start-run", s::CMD_START_RUN.get(), StartRun, [], None),
        cmd!("saved-flows", s::CMD_FLOWS.get(), OpenFlows, [], None),
        cmd!(
            "workspaces",
            s::CMD_WORKSPACES.get(),
            OpenWorkspaces,
            [],
            None
        ),
        cmd!(
            "save-workspace",
            s::CMD_SAVE_WORKSPACE.get(),
            SaveWorkspace,
            [],
            None
        ),
    ]
}

/// Binds every command's keys.
pub fn bind(cx: &mut App) {
    let mut bindings = Vec::new();
    for c in commands() {
        let predicate = c.context.map(|ctx| {
            KeyBindingContextPredicate::parse(ctx)
                .expect("valid key context")
                .into()
        });
        for k in c.keys {
            match KeyBinding::load(k, (c.action)(), predicate.clone(), false, None, cx) {
                Ok(b) => bindings.push(b),
                Err(e) => tracing::warn!("bad key binding {k}: {e:?}"),
            }
        }
    }
    // A window-wide key does nothing while a menu has the keyboard (F1 opened the shortcut sheet
    // beneath an open menu): a later `NoAction` in the menu's context outranks it.
    for c in commands().iter().filter(|c| c.context.is_none()) {
        for k in c.keys {
            match KeyBinding::load(k, Box::new(NoAction), Some(menu_context()), false, None, cx) {
                Ok(b) => bindings.push(b),
                Err(e) => tracing::warn!("bad key binding {k}: {e:?}"),
            }
        }
    }
    cx.bind_keys(bindings);
}

/// gpui-kit's menu key context.
fn menu_context() -> std::rc::Rc<KeyBindingContextPredicate> {
    KeyBindingContextPredicate::parse("PopupMenu")
        .expect("valid key context")
        .into()
}

/// A key as the user reads it: `ctrl-shift-p` becomes `Ctrl+Shift+P`.
pub fn pretty(keys: &str) -> String {
    // A trailing `-` is the minus key itself (`ctrl--`).
    let (body, minus) = match keys.strip_suffix("--") {
        Some(b) => (b, true),
        None => (keys, false),
    };
    let mut parts: Vec<String> = body
        .split('-')
        .filter(|p| !p.is_empty())
        .map(|p| match p {
            "ctrl" => "Ctrl".into(),
            "cmd" => "Cmd".into(),
            "shift" => "Shift".into(),
            "alt" => "Alt".into(),
            "enter" => "Enter".into(),
            "escape" => "Esc".into(),
            "tab" => "Tab".into(),
            "left" => "←".into(),
            "right" => "→".into(),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "pagedown" => "PgDn".into(),
            "pageup" => "PgUp".into(),
            other => other.to_uppercase(),
        })
        .collect();
    if minus {
        parts.push("-".into());
    }
    parts.join("+")
}

/// The keys of a command as shown beside it, e.g. `F1 / Ctrl+/`.
pub fn shown_keys(c: &Command) -> String {
    c.keys
        .iter()
        .map(|k| pretty(k))
        .collect::<Vec<_>>()
        .join(" / ")
}

/// A tooltip naming a command and its keys, `Switch repository… (Ctrl+Shift+O)`, for the
/// visible button that does the same (every panel has a visible way in, 2026-12-16).
pub fn tip_with_keys(id: &str) -> String {
    match commands().into_iter().find(|c| c.id == id) {
        Some(c) if !c.keys.is_empty() => format!("{} ({})", c.label, shown_keys(&c)),
        Some(c) => c.label.to_string(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests;
