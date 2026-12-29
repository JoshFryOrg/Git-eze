//! The shortcut sheet's headings, and which heading each command sits under.

use super::Command;
use crate::ui::strings as s;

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
            Area::General => s::AREA_GENERAL.get(),
            Area::Tabs => s::AREA_TABS.get(),
            Area::View => s::AREA_VIEW.get(),
            Area::Graph => s::AREA_GRAPH.get(),
            Area::Search => s::AREA_SEARCH.get(),
            Area::Files => s::AREA_FILES.get(),
            Area::Diff => s::AREA_DIFF.get(),
            Area::Commit => s::AREA_COMMIT.get(),
            Area::Branches => s::AREA_BRANCHES.get(),
            Area::Operations => s::AREA_OPERATIONS.get(),
            Area::GitHub => s::AREA_GITHUB.get(),
            Area::Ai => s::AREA_AI.get(),
        }
    }
}

/// The area a command id belongs to (one place, so a new command is filed by adding its id).
pub fn area_of(id: &str) -> Area {
    match id {
        "open-repo"
        | "switch-repo"
        | "new-repo"
        | "set-alias"
        | "new-tab"
        | "close-tab"
        | "reopen-tab"
        | "next-tab"
        | "prev-tab"
        | "new-window"
        | "quit"
        | "move-tab-to-new-window"
        | "workspaces"
        | "save-workspace" => Area::Tabs,
        "toggle-log" | "toggle-timeline" | "toggle-terminal" | "leave-terminal"
        | "toggle-theme" | "zoom-in" | "zoom-out" | "zoom-reset" | "focus-graph" | "sort-files"
        | "focus-files" | "focus-diff" | "go-back" | "go-forward" | "toggle-sidebar"
        | "collapse-sections" | "expand-sections" | "show-notices" => Area::View,
        "select-next"
        | "select-prev"
        | "grow-pick-next"
        | "grow-pick-prev"
        | "clear-picks"
        | "stop-auto-scroll"
        | "toggle-first-parent"
        | "toggle-merges-only"
        | "switch-view"
        | "save-view"
        | "choose-folders"
        | "make-faster"
        | "edit-commit-message"
        | "cancel-commit-message" => Area::Graph,
        "open-search"
        | "search-next"
        | "search-prev"
        | "search-box-next"
        | "search-box-prev"
        | "close-search"
        | "filter-branches"
        | "close-branch-filter" => Area::Search,
        "file-next" | "file-prev" | "open-file" | "collapse-folders" | "expand-folders"
        | "stage-all" | "unstage-all" | "edit-file" | "save-file" | "back-to-diff"
        | "open-in-editor" => Area::Files,
        "close-diff"
        | "find-in-diff"
        | "next-hunk"
        | "prev-hunk"
        | "copy-diff-lines"
        | "toggle-ignore-whitespace"
        | "toggle-wrap"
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
        "fetch" | "pull" | "push" | "new-branch" | "fork-repo" | "add-remote" | "remove-remote"
        | "switch-branch" | "stash" | "pop-stash" => Area::Branches,
        "open-resolver" | "continue-operation" | "abort-operation" | "bisect-good"
        | "bisect-bad" | "bisect-skip" | "bisect-run" | "bisect-stop" | "saved-flows" => {
            Area::Operations
        }
        "switch-account"
        | "sign-in"
        | "start-run"
        | "pr-filter-assigned"
        | "pr-filter-review-requested"
        | "pr-filter-all"
        | "pr-tab-conversation"
        | "pr-tab-commits"
        | "pr-tab-files"
        | "pr-tab-checks"
        | "send-comment"
        | "issue-filter-open"
        | "issue-filter-closed"
        | "issue-filter-mine" => Area::GitHub,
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
