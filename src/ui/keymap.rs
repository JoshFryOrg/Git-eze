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
        SelectNext,
        SelectPrev,
        SearchBoxNext,
        SearchBoxPrev,
        StopAutoScroll,
        CommitStaged,
        StageAllAndCommit,
        AiCommitMessage,
        AiReview,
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
        NextTab,
        PrevTab,
        NewWindow,
        MoveTabToNewWindow,
        SwitchRepo,
        NewRepo,
        CommandPalette,
        ShortcutSheet,
        GoBack,
        GoForward,
        FocusGraph,
        FocusFiles,
        FocusDiff,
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

/// The shortcut sheet's headings, in the order it shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Area {
    General,
    Tabs,
    View,
    Graph,
    Search,
    Files,
    Diff,
    Commit,
    Branches,
    Operations,
    GitHub,
    Ai,
}

impl Area {
    pub fn label(self) -> &'static str {
        match self {
            Area::General => s::AREA_GENERAL,
            Area::Tabs => s::AREA_TABS,
            Area::View => s::AREA_VIEW,
            Area::Graph => s::AREA_GRAPH,
            Area::Search => s::AREA_SEARCH,
            Area::Files => s::AREA_FILES,
            Area::Diff => s::AREA_DIFF,
            Area::Commit => s::AREA_COMMIT,
            Area::Branches => s::AREA_BRANCHES,
            Area::Operations => s::AREA_OPERATIONS,
            Area::GitHub => s::AREA_GITHUB,
            Area::Ai => s::AREA_AI,
        }
    }
}

/// The area a command id belongs to (one place, so a new command is filed by adding its id).
pub fn area_of(id: &str) -> Area {
    match id {
        "open-repo"
        | "switch-repo"
        | "new-repo"
        | "new-tab"
        | "close-tab"
        | "next-tab"
        | "prev-tab"
        | "new-window"
        | "move-tab-to-new-window"
        | "workspaces"
        | "save-workspace" => Area::Tabs,
        "toggle-log" | "toggle-timeline" | "toggle-theme" | "zoom-in" | "zoom-out"
        | "zoom-reset" | "focus-graph" | "focus-files" | "focus-diff" | "go-back"
        | "go-forward" | "toggle-sidebar" | "collapse-sections" | "expand-sections"
        | "show-notices" => Area::View,
        "select-next"
        | "select-prev"
        | "stop-auto-scroll"
        | "toggle-first-parent"
        | "toggle-merges-only"
        | "switch-view"
        | "save-view"
        | "choose-folders"
        | "make-faster" => Area::Graph,
        "open-search" | "search-next" | "search-prev" | "search-box-next" | "search-box-prev"
        | "close-search" => Area::Search,
        "file-next" | "file-prev" | "open-file" | "collapse-folders" | "expand-folders"
        | "stage-all" | "unstage-all" | "edit-file" | "save-file" | "back-to-diff"
        | "open-in-editor" => Area::Files,
        "close-diff"
        | "find-in-diff"
        | "next-hunk"
        | "prev-hunk"
        | "copy-diff-lines"
        | "toggle-ignore-whitespace"
        | "toggle-whole-file"
        | "toggle-rendered"
        | "cycle-word-highlight"
        | "stage-selected-lines"
        | "select-line-down"
        | "select-line-up"
        | "what-happened"
        | "comment-on-line"
        | "suggest-change" => Area::Diff,
        "commit-staged"
        | "stage-all-and-commit"
        | "pick-commit-type"
        | "insert-issue-key"
        | "use-commit-template"
        | "set-up-signing"
        | "undo"
        | "redo" => Area::Commit,
        "fetch" | "pull" | "push" | "new-branch" | "stash" | "pop-stash" => Area::Branches,
        "open-resolver" | "continue-operation" | "abort-operation" | "bisect-good"
        | "bisect-bad" | "bisect-skip" | "bisect-run" | "bisect-stop" => Area::Operations,
        "switch-account"
        | "sign-in"
        | "pr-filter-assigned"
        | "pr-filter-review-requested"
        | "pr-filter-all" => Area::GitHub,
        id if id.starts_with("ai-") => Area::Ai,
        _ => Area::General,
    }
}

/// `shown` (indexes into `cmds`) grouped under their areas, areas in sheet order, each
/// group keeping `shown`'s order. Empty areas are left out.
pub fn by_area(cmds: &[Command], shown: &[usize]) -> Vec<(Area, Vec<usize>)> {
    let mut groups: std::collections::BTreeMap<Area, Vec<usize>> = Default::default();
    for &i in shown {
        groups.entry(cmds[i].area).or_default().push(i);
    }
    groups.into_iter().collect()
}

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
            s::CMD_PALETTE,
            CommandPalette,
            [concat!(MOD!(), "-shift-p"), concat!(MOD!(), "-p")],
            None
        ),
        cmd!(
            "shortcut-sheet",
            s::CMD_SHORTCUTS,
            ShortcutSheet,
            ["f1", concat!(MOD!(), "-/")],
            None
        ),
        cmd!(
            "open-repo",
            s::OPEN_REPO,
            OpenRepo,
            [concat!(MOD!(), "-o")],
            None
        ),
        cmd!(
            "switch-repo",
            s::CMD_SWITCH_REPO,
            SwitchRepo,
            [concat!(MOD!(), "-shift-o")],
            None
        ),
        cmd!("new-repo", s::NEW_REPO_MENU, NewRepo, [], None),
        cmd!(
            "new-tab",
            s::CMD_NEW_TAB,
            NewTab,
            [concat!(MOD!(), "-t")],
            None
        ),
        cmd!(
            "close-tab",
            s::CMD_CLOSE_TAB,
            CloseTab,
            [concat!(MOD!(), "-w")],
            None
        ),
        cmd!("next-tab", s::CMD_NEXT_TAB, NextTab, ["ctrl-tab"], None),
        cmd!(
            "prev-tab",
            s::CMD_PREV_TAB,
            PrevTab,
            ["ctrl-shift-tab"],
            None
        ),
        cmd!(
            "new-window",
            s::CMD_NEW_WINDOW,
            NewWindow,
            [concat!(MOD!(), "-shift-n")],
            None
        ),
        cmd!(
            "move-tab-to-new-window",
            s::TAB_MOVE_NEW_WINDOW,
            MoveTabToNewWindow,
            [],
            None
        ),
        cmd!(
            "refresh",
            s::REFRESH,
            Refresh,
            ["f5", concat!(MOD!(), "-r")],
            None
        ),
        cmd!(
            "toggle-log",
            s::CMD_TOGGLE_LOG,
            ToggleLog,
            [concat!(MOD!(), "-`")],
            None
        ),
        cmd!(
            "toggle-timeline",
            s::CMD_TOGGLE_TIMELINE,
            ToggleTimeline,
            [],
            None
        ),
        cmd!(
            "open-settings",
            s::CMD_SETTINGS,
            OpenSettings,
            [concat!(MOD!(), "-,")],
            None
        ),
        cmd!(
            "settings-search",
            s::CMD_SETTINGS_SEARCH,
            SettingsSearch,
            [concat!(MOD!(), "-f")],
            Some("Settings")
        ),
        cmd!(
            "settings-next-group",
            s::CMD_SETTINGS_NEXT,
            SettingsNextGroup,
            ["alt-down", "ctrl-pagedown"],
            Some("Settings")
        ),
        cmd!(
            "settings-prev-group",
            s::CMD_SETTINGS_PREV,
            SettingsPrevGroup,
            ["alt-up", "ctrl-pageup"],
            Some("Settings")
        ),
        cmd!("open-updates", s::CMD_UPDATES, OpenUpdates, [], None),
        cmd!("show-welcome", s::CMD_SHOW_WELCOME, ShowWelcome, [], None),
        cmd!(
            "switch-account",
            s::CMD_SWITCH_ACCOUNT,
            SwitchAccount,
            [],
            None
        ),
        cmd!("sign-in", s::CMD_SIGN_IN, SignIn, [], None),
        cmd!("toggle-theme", s::CMD_TOGGLE_THEME, ToggleTheme, [], None),
        cmd!(
            "zoom-in",
            s::CMD_ZOOM_IN,
            ZoomIn,
            [concat!(MOD!(), "-="), concat!(MOD!(), "-shift-=")],
            None
        ),
        cmd!(
            "zoom-out",
            s::CMD_ZOOM_OUT,
            ZoomOut,
            [concat!(MOD!(), "--"), concat!(MOD!(), "-shift-_")],
            None
        ),
        cmd!(
            "zoom-reset",
            s::CMD_ZOOM_RESET,
            ZoomReset,
            [concat!(MOD!(), "-0")],
            None
        ),
        cmd!(
            "focus-graph",
            s::CMD_FOCUS_GRAPH,
            FocusGraph,
            [concat!(MOD!(), "-1")],
            None
        ),
        cmd!(
            "focus-files",
            s::CMD_FOCUS_FILES,
            FocusFiles,
            [concat!(MOD!(), "-2")],
            None
        ),
        cmd!(
            "focus-diff",
            s::CMD_FOCUS_DIFF,
            FocusDiff,
            [concat!(MOD!(), "-3")],
            None
        ),
        cmd!("go-back", s::CMD_BACK, GoBack, ["alt-left"], None),
        cmd!("go-forward", s::CMD_FORWARD, GoForward, ["alt-right"], None),
        cmd!(
            "select-next",
            s::CMD_NEXT_COMMIT,
            SelectNext,
            ["down", "j"],
            G
        ),
        cmd!(
            "select-prev",
            s::CMD_PREV_COMMIT,
            SelectPrev,
            ["up", "k"],
            G
        ),
        cmd!("file-next", s::CMD_NEXT_FILE, FileNext, ["down", "j"], F),
        cmd!("file-prev", s::CMD_PREV_FILE, FilePrev, ["up", "k"], F),
        cmd!("open-file", s::CMD_OPEN_FILE, OpenFile, ["enter"], F),
        cmd!("close-diff", s::CMD_CLOSE_DIFF, CloseDiff, ["escape"], D),
        cmd!(
            "find-in-diff",
            s::CMD_FIND_IN_DIFF,
            FindInDiff,
            [concat!(MOD!(), "-f")],
            D
        ),
        cmd!("next-hunk", s::CMD_NEXT_HUNK, NextHunk, ["f7"], D),
        cmd!("prev-hunk", s::CMD_PREV_HUNK, PrevHunk, ["shift-f7"], D),
        cmd!(
            "copy-diff-lines",
            s::CMD_COPY_DIFF_LINES,
            CopyDiffLines,
            [concat!(MOD!(), "-c")],
            D
        ),
        cmd!(
            "toggle-ignore-whitespace",
            s::CMD_IGNORE_WHITESPACE,
            ToggleIgnoreWhitespace,
            [],
            None
        ),
        cmd!(
            "toggle-whole-file",
            s::DIFF_WHOLE_FILE,
            ToggleWholeFile,
            [],
            None
        ),
        cmd!("toggle-rendered", s::CMD_RENDERED, ToggleRendered, [], None),
        cmd!(
            "cycle-word-highlight",
            s::CMD_WORD_HIGHLIGHT,
            CycleWordHighlight,
            [],
            None
        ),
        cmd!(
            "edit-file",
            s::CMD_EDIT_FILE,
            EditFile,
            [concat!(MOD!(), "-e")],
            D
        ),
        cmd!(
            "save-file",
            s::CMD_SAVE_FILE,
            SaveFile,
            [concat!(MOD!(), "-s")],
            Some("FileEditor")
        ),
        cmd!(
            "back-to-diff",
            s::CMD_BACK_TO_DIFF,
            BackToDiff,
            [],
            Some("FileEditor")
        ),
        cmd!(
            "open-in-editor",
            s::CMD_OPEN_IN_EDITOR,
            OpenInEditor,
            [],
            None
        ),
        cmd!(
            "open-search",
            s::CMD_SEARCH,
            OpenSearch,
            [concat!(MOD!(), "-f")],
            None
        ),
        cmd!("search-next", s::CMD_SEARCH_NEXT, SearchNext, ["f3"], None),
        cmd!(
            "search-prev",
            s::CMD_SEARCH_PREV,
            SearchPrev,
            ["shift-f3"],
            None
        ),
        // In the box itself ("SearchBar > Input"), so they outrank the box's own Up and Down.
        cmd!(
            "search-box-next",
            s::CMD_SEARCH_BOX_NEXT,
            SearchBoxNext,
            ["down"],
            Some("SearchBar > Input")
        ),
        cmd!(
            "search-box-prev",
            s::CMD_SEARCH_BOX_PREV,
            SearchBoxPrev,
            ["up", "shift-enter"],
            Some("SearchBar > Input")
        ),
        cmd!(
            "close-search",
            s::CMD_CLOSE_SEARCH,
            CloseSearch,
            ["escape"],
            Some("SearchBar")
        ),
        // In the window's context, not everywhere: a binding with no context outranks every deeper
        // one, so it took Escape from an open menu.
        cmd!(
            "stop-auto-scroll",
            s::CMD_STOP_AUTOSCROLL,
            StopAutoScroll,
            ["escape"],
            Some("Tab")
        ),
        cmd!(
            "commit-staged",
            s::CMD_COMMIT,
            CommitStaged,
            [concat!(MOD!(), "-enter")],
            None
        ),
        cmd!(
            "stage-all-and-commit",
            s::CMD_STAGE_AND_COMMIT,
            StageAllAndCommit,
            [concat!(MOD!(), "-shift-enter")],
            None
        ),
        cmd!(
            "ai-commit-message",
            s::AI_MESSAGE,
            AiCommitMessage,
            [concat!(MOD!(), "-alt-m")],
            None
        ),
        cmd!("ai-review", s::AI_REVIEW, AiReview, [], None),
        cmd!(
            "ai-explain-commit",
            s::AI_EXPLAIN_COMMIT,
            AiExplainCommit,
            [],
            None
        ),
        cmd!(
            "ai-release-notes",
            s::AI_RELEASE_NOTES,
            AiReleaseNotes,
            [],
            None
        ),
        cmd!(
            "ai-accept-message",
            s::AI_USE_MESSAGE,
            AiAcceptMessage,
            [concat!(MOD!(), "-alt-enter")],
            None
        ),
        cmd!(
            "ai-discard-message",
            s::AI_DISCARD_MESSAGE,
            AiDiscardMessage,
            [],
            None
        ),
        cmd!(
            "stage-all",
            s::STAGE_ALL,
            StageAll,
            [concat!(MOD!(), "-shift-s")],
            None
        ),
        cmd!(
            "unstage-all",
            s::UNSTAGE_ALL,
            UnstageAll,
            [concat!(MOD!(), "-shift-u")],
            None
        ),
        cmd!("undo", s::UNDO, Undo, [concat!(MOD!(), "-z")], None),
        cmd!(
            "redo",
            s::REDO,
            Redo,
            [concat!(MOD!(), "-shift-z"), concat!(MOD!(), "-y")],
            None
        ),
        cmd!("fetch", s::CMD_FETCH, Fetch, [], None),
        cmd!("pull", s::CMD_PULL, Pull, [], None),
        cmd!("push", s::CMD_PUSH, Push, [], None),
        cmd!("new-branch", s::CMD_NEW_BRANCH, NewBranch, [], None),
        cmd!("stash", s::STASH, Stash, [], None),
        cmd!("pop-stash", s::POP, PopStash, [], None),
        cmd!(
            "toggle-first-parent",
            s::WALK_FIRST_PARENT,
            ToggleFirstParent,
            [],
            None
        ),
        cmd!(
            "toggle-merges-only",
            s::WALK_MERGES_ONLY,
            ToggleMergesOnly,
            [],
            None
        ),
        cmd!(
            "toggle-sidebar",
            s::CMD_TOGGLE_SIDEBAR,
            ToggleSidebar,
            [concat!(MOD!(), "-b")],
            None
        ),
        cmd!(
            "collapse-sections",
            s::CMD_COLLAPSE_SECTIONS,
            CollapseSections,
            [],
            None
        ),
        cmd!(
            "expand-sections",
            s::CMD_EXPAND_SECTIONS,
            ExpandSections,
            [],
            None
        ),
        cmd!(
            "collapse-folders",
            s::CMD_COLLAPSE_FOLDERS,
            CollapseFolders,
            ["left"],
            F
        ),
        cmd!(
            "expand-folders",
            s::CMD_EXPAND_FOLDERS,
            ExpandFolders,
            ["right"],
            F
        ),
        cmd!(
            "pr-filter-assigned",
            s::CMD_PR_ASSIGNED,
            PrFilterAssigned,
            [],
            None
        ),
        cmd!(
            "pr-filter-review-requested",
            s::CMD_PR_REVIEW,
            PrFilterReviewRequested,
            [],
            None
        ),
        cmd!("pr-filter-all", s::CMD_PR_ALL, PrFilterAll, [], None),
        cmd!(
            "open-resolver",
            s::CMD_OPEN_RESOLVER,
            OpenResolver,
            [],
            None
        ),
        cmd!(
            "continue-operation",
            s::CMD_CONTINUE_OP,
            ContinueOperation,
            [],
            None
        ),
        cmd!("abort-operation", s::CMD_ABORT_OP, AbortOperation, [], None),
        cmd!(
            "stage-selected-lines",
            s::CMD_STAGE_LINES,
            StageSelectedLines,
            ["s"],
            D
        ),
        cmd!(
            "select-line-down",
            s::CMD_SELECT_LINE_DOWN,
            SelectLineDown,
            ["shift-down"],
            D
        ),
        cmd!(
            "select-line-up",
            s::CMD_SELECT_LINE_UP,
            SelectLineUp,
            ["shift-up"],
            D
        ),
        cmd!(
            "pick-commit-type",
            s::CMD_PICK_COMMIT_TYPE,
            PickCommitType,
            [concat!(MOD!(), "-alt-t")],
            None
        ),
        cmd!(
            "insert-issue-key",
            s::CMD_INSERT_ISSUE_KEY,
            InsertIssueKey,
            [],
            None
        ),
        cmd!(
            "use-commit-template",
            s::CMD_USE_TEMPLATE,
            UseCommitTemplate,
            [],
            None
        ),
        cmd!("switch-view", s::CMD_SWITCH_VIEW, SwitchView, [], None),
        cmd!("save-view", s::CMD_SAVE_VIEW, SaveView, [], None),
        cmd!("bisect-good", s::CMD_BISECT_GOOD, BisectGood, [], None),
        cmd!("bisect-bad", s::CMD_BISECT_BAD, BisectBad, [], None),
        cmd!("bisect-skip", s::CMD_BISECT_SKIP, BisectSkip, [], None),
        cmd!("bisect-run", s::CMD_BISECT_RUN, BisectRun, [], None),
        cmd!("bisect-stop", s::CMD_BISECT_STOP, BisectStop, [], None),
        cmd!(
            "what-happened",
            s::CMD_WHAT_HAPPENED,
            WhatHappened,
            ["alt-w"],
            D
        ),
        cmd!(
            "comment-on-line",
            s::CMD_COMMENT_ON_LINE,
            CommentOnLine,
            ["alt-c"],
            D
        ),
        cmd!(
            "suggest-change",
            s::CMD_SUGGEST_CHANGE,
            SuggestChange,
            ["alt-s"],
            D
        ),
        cmd!("show-notices", s::CMD_NOTICES, ShowNotices, [], None),
        cmd!("choose-folders", s::CMD_SPARSE, ChooseFolders, [], None),
        cmd!("make-faster", s::CMD_TUNES, MakeFaster, [], None),
        cmd!("set-up-signing", s::CMD_SIGNING, SetUpSigning, [], None),
        cmd!("workspaces", s::CMD_WORKSPACES, OpenWorkspaces, [], None),
        cmd!(
            "save-workspace",
            s::CMD_SAVE_WORKSPACE,
            SaveWorkspace,
            [],
            None
        ),
    ]
}

/// What a command is on the command line (CLI plan phase 5): the `git-eze-cli` words that do the
/// same, or why it has no equivalent (pure view navigation, never silently missing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cli {
    /// The command line that does it, e.g. `stage --all`.
    Command(&'static str),
    /// Only meaningful in a window; the reason.
    UiOnly(&'static str),
}

/// The command-line side of the command `id`; `None` for an id with no entry (a test refuses).
pub fn cli(id: &str) -> Option<Cli> {
    Some(match id {
        "command-palette" => {
            Cli::UiOnly("the palette is how the app finds commands; `git-eze-cli help` lists them")
        }
        "shortcut-sheet" => Cli::Command("help"),
        "open-repo" => Cli::Command("repo open"),
        "switch-repo" => Cli::Command("tab open"),
        "new-repo" => Cli::Command("repo init"),
        "new-tab" => Cli::UiOnly(
            "an empty tab shows the welcome screen; `tab open <path>` opens a repository",
        ),
        "close-tab" => Cli::Command("tab close"),
        "next-tab" => Cli::Command("tab focus"),
        "prev-tab" => Cli::Command("tab focus"),
        "new-window" => Cli::Command("window new"),
        "move-tab-to-new-window" => Cli::Command("tab move --new-window"),
        "refresh" => Cli::UiOnly("the app re-reads after every outside change"),
        "toggle-log" => Cli::Command("log-commands"),
        "toggle-timeline" => Cli::Command("timeline list"),
        "open-settings" => Cli::Command("settings list"),
        "settings-search" => Cli::Command("settings get"),
        "settings-next-group" => Cli::UiOnly("moving through the settings page"),
        "settings-prev-group" => Cli::UiOnly("moving through the settings page"),
        "open-updates" => Cli::Command("update check"),
        "show-welcome" => Cli::UiOnly("the welcome screen"),
        "switch-account" => Cli::Command("account use"),
        "sign-in" => Cli::UiOnly(
            "signing in pastes a token into gh or opens the browser; run `gh auth login`",
        ),
        "toggle-theme" => Cli::Command("theme toggle"),
        "zoom-in" => Cli::Command("settings set ui_scale"),
        "zoom-out" => Cli::Command("settings set ui_scale"),
        "zoom-reset" => Cli::Command("settings reset ui_scale"),
        "focus-graph" => Cli::UiOnly("keyboard focus"),
        "focus-files" => Cli::UiOnly("keyboard focus"),
        "focus-diff" => Cli::UiOnly("keyboard focus"),
        "go-back" => Cli::UiOnly("the view history"),
        "go-forward" => Cli::UiOnly("the view history"),
        "select-next" => Cli::UiOnly("selection"),
        "select-prev" => Cli::UiOnly("selection"),
        "file-next" => Cli::UiOnly("selection"),
        "file-prev" => Cli::UiOnly("selection"),
        "open-file" => Cli::Command("diff"),
        "close-diff" => Cli::UiOnly("what the window shows"),
        "find-in-diff" => Cli::UiOnly("finding text in the view"),
        "next-hunk" => Cli::UiOnly("scrolling the view"),
        "prev-hunk" => Cli::UiOnly("scrolling the view"),
        "copy-diff-lines" => Cli::UiOnly("the clipboard"),
        "toggle-ignore-whitespace" => Cli::UiOnly("a view option"),
        "toggle-whole-file" => Cli::UiOnly("a view option"),
        "toggle-rendered" => Cli::UiOnly("a view option"),
        "cycle-word-highlight" => Cli::UiOnly("a view option"),
        "edit-file" => Cli::UiOnly("the in-app editor"),
        "save-file" => Cli::UiOnly("the in-app editor"),
        "back-to-diff" => Cli::UiOnly("the in-app editor"),
        "open-in-editor" => Cli::UiOnly("starts the user's own editor"),
        "open-search" => Cli::Command("search"),
        "search-next" => Cli::UiOnly("moving through search results in the view"),
        "search-prev" => Cli::UiOnly("moving through search results in the view"),
        "close-search" => Cli::UiOnly("what the window shows"),
        "search-box-next" | "search-box-prev" => {
            Cli::UiOnly("moving through search results in the view")
        }
        "stop-auto-scroll" => Cli::UiOnly("scrolling the view"),
        "commit-staged" => Cli::Command("commit"),
        "stage-all-and-commit" => Cli::Command("commit --all"),
        "ai-commit-message" => Cli::Command("ai commit-message"),
        "ai-review" => Cli::Command("ai review"),
        "ai-explain-commit" => Cli::Command("ai explain"),
        "ai-release-notes" => Cli::Command("ai summarize"),
        "ai-accept-message" | "ai-discard-message" => Cli::UiOnly(
            "acts on the suggestion shown in the commit box; `ai commit-message` prints its own",
        ),
        "stage-all" => Cli::Command("stage --all"),
        "unstage-all" => Cli::Command("unstage --all"),
        "undo" => Cli::Command("undo"),
        "redo" => Cli::Command("redo"),
        "fetch" => Cli::Command("fetch"),
        "pull" => Cli::Command("pull"),
        "push" => Cli::Command("push"),
        "new-branch" => Cli::Command("branch create"),
        "stash" => Cli::Command("stash save"),
        "pop-stash" => Cli::Command("stash pop"),
        "toggle-first-parent" => Cli::UiOnly("a graph filter of the window"),
        "toggle-merges-only" => Cli::UiOnly("a graph filter of the window"),
        "toggle-sidebar" => Cli::UiOnly("the layout"),
        "collapse-sections" => Cli::UiOnly("the layout"),
        "expand-sections" => Cli::UiOnly("the layout"),
        "collapse-folders" => Cli::UiOnly("the layout"),
        "expand-folders" => Cli::UiOnly("the layout"),
        "pr-filter-assigned" => Cli::Command("pr list --assigned"),
        "pr-filter-review-requested" => Cli::Command("pr list --review-requested"),
        "pr-filter-all" => Cli::Command("pr list --all"),
        "open-resolver" => Cli::Command("conflict list"),
        "continue-operation" => Cli::Command("continue"),
        "abort-operation" => Cli::Command("abort"),
        "stage-selected-lines" => Cli::Command("stage --lines"),
        "select-line-down" | "select-line-up" => Cli::UiOnly("selection"),
        "switch-view" => Cli::Command("view show"),
        "save-view" => Cli::Command("view save"),
        "what-happened" => Cli::Command("why"),
        "comment-on-line" => Cli::Command("pr comment --path --line"),
        "suggest-change" => Cli::Command("pr comment --suggest"),
        "show-notices" => Cli::Command("notifications list"),
        "choose-folders" => Cli::Command("sparse set"),
        "make-faster" => Cli::Command("tune list"),
        "set-up-signing" => Cli::Command("signing setup"),
        "workspaces" => Cli::Command("workspace list"),
        "save-workspace" => Cli::Command("workspace save"),
        "bisect-good" => Cli::Command("bisect good"),
        "bisect-bad" => Cli::Command("bisect bad"),
        "bisect-skip" => Cli::Command("bisect skip"),
        "bisect-run" => Cli::Command("bisect run"),
        "bisect-stop" => Cli::Command("bisect reset"),
        "pick-commit-type" | "insert-issue-key" | "use-commit-template" => {
            Cli::Command("commit-help")
        }
        _ => return None,
    })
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
mod tests {
    use super::{Area, area_of, by_area, commands, pretty};

    #[test]
    fn the_sheet_groups_every_command_under_an_area() {
        let cmds = commands();
        let general: Vec<&str> = cmds
            .iter()
            .filter(|c| c.area == Area::General)
            .map(|c| c.id)
            .collect();
        assert_eq!(
            general,
            [
                "command-palette",
                "shortcut-sheet",
                "refresh",
                "open-settings",
                "settings-search",
                "settings-next-group",
                "settings-prev-group",
                "open-updates",
                "show-welcome",
            ],
            "a new command is filed under an area in area_of"
        );
        let all: Vec<usize> = (0..cmds.len()).collect();
        let groups = by_area(&cmds, &all);
        assert_eq!(groups[0].0, Area::General);
        assert!(groups.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(groups.iter().map(|g| g.1.len()).sum::<usize>(), cmds.len());
        assert_eq!(area_of("ai-review"), Area::Ai);
    }

    #[test]
    fn no_key_is_bound_twice_in_one_context() {
        let mut seen = std::collections::HashSet::new();
        for c in commands() {
            for k in c.keys {
                assert!(
                    seen.insert((k.to_string(), c.context)),
                    "{k} in {:?} is bound twice",
                    c.context
                );
            }
        }
        // The rebase editor's own keys live in the "Rebase" context only.
        assert!(commands().iter().all(|c| c.context != Some("Rebase")));
    }

    #[test]
    fn every_command_has_a_label_and_distinct_labels() {
        let mut labels = std::collections::HashSet::new();
        for c in commands() {
            assert!(!c.label.is_empty());
            assert!(labels.insert(c.label), "{} listed twice", c.label);
        }
    }

    #[test]
    fn every_command_has_a_stable_unique_id_and_a_command_line_side() {
        use super::{Cli, cli};
        let mut ids = std::collections::HashSet::new();
        for c in commands() {
            assert!(!c.id.is_empty(), "{} has no id", c.label);
            assert!(
                c.id.chars().all(|ch| ch.is_ascii_lowercase() || ch == '-'),
                "{} is not kebab-case",
                c.id
            );
            assert!(ids.insert(c.id), "{} is used twice", c.id);
            match cli(c.id) {
                None => panic!(
                    "{} has neither a command line nor a UiOnly reason in keymap::cli",
                    c.id
                ),
                Some(Cli::UiOnly(why)) => assert!(!why.is_empty()),
                Some(Cli::Command(words)) => {
                    let w: Vec<&str> = words.split_whitespace().collect();
                    let two = w.get(1).map(|v| format!("{}.{v}", w[0]));
                    let found = two
                        .as_deref()
                        .and_then(crate::cli::table::find)
                        .or_else(|| crate::cli::table::find(w[0]));
                    assert!(
                        found.is_some(),
                        "{} names `{words}`, not a CLI command",
                        c.id
                    );
                }
            }
        }
    }

    /// The ids are a promise to scripts and agents: renaming one is a deliberate change here.
    #[test]
    fn ids_are_stable() {
        let ids: Vec<&str> = commands().iter().map(|c| c.id).collect();
        let want: Vec<&str> = include_str!("keymap_ids.txt").lines().collect();
        assert_eq!(
            ids, want,
            "a keymap id changed: update src/ui/keymap_ids.txt on purpose"
        );
    }

    #[test]
    fn keys_read_as_people_write_them() {
        assert_eq!(pretty("ctrl-shift-p"), "Ctrl+Shift+P");
        assert_eq!(pretty("ctrl--"), "Ctrl+-");
        assert_eq!(pretty("alt-left"), "Alt+←");
        assert_eq!(pretty("f1"), "F1");
        assert_eq!(pretty("ctrl-/"), "Ctrl+/");
    }
}
