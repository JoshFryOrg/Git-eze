//! The app's one icon map (rulebook `ui.md`, "Consistent by default"): one icon per action or
//! thing, and one meaning per icon, so every surface shows the same picture for the same job.
//! Views name icons only through these constants and draw them through [`toolbar`], [`row`] or
//! [`inline`], the three sizes (a scan test in `ui::scan` holds both rules).
//!
//! A constant defined as another constant (`MENU_CARET = DISCLOSURE_OPEN`) is the same meaning
//! under a second name; a new picture always gets its own `IconName::` line, and the scan test
//! fails when two lines name the same picture.

use gpui_kit::Styled as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;

// Sizes
// In rems (gpui's spacing scale), so they follow the font size and the zoom.

/// The main toolbar's icons (1em).
pub fn toolbar(icon: IconName) -> Icon {
    Icon::new(icon).size_4()
}

/// An icon at the start of a list row or section header (0.875em).
pub fn row(icon: IconName) -> Icon {
    Icon::new(icon).size_3p5()
}

/// An icon inside a line of text, a chip or a label, and a row's trailing marks (0.75em).
pub fn inline(icon: IconName) -> Icon {
    Icon::new(icon).size_3()
}

// Repositories and windows

/// A worktree: a pine tree, which reads as a tree at small sizes where the round one looks like
/// a bell (maintainer's request, 2026-12-15). Sidebar section and rows, the graph's "checked out
/// in another worktree" mark and worktree tabs (right-click menus carry no icons).
pub const WORKTREE: IconName = IconName::TreePine;
/// The repository's main folder, seen from one of its worktrees (maintainer, 2026-12-30).
pub const MAIN_FOLDER: IconName = IconName::House;
/// Open a repository from a folder: the toolbar's Open, its overflow menu, the welcome and the
/// empty window. Nothing else shows an open folder.
pub const OPEN_REPO: IconName = IconName::FolderOpen;
/// Clone a repository: the toolbar's Clone, the welcome and the empty window.
pub const CLONE: IconName = IconName::FolderDown;
/// A new, empty repository: the welcome, the Open menu, the repository picker and the palette.
pub const NEW_REPO: IconName = IconName::FolderPlus;
/// A repository in a list (the welcome's and the empty window's recent repositories).
pub const REPO: IconName = IconName::FolderGit2;
/// A folder in a file tree (open or closed: the chevron beside it says which).
pub const FOLDER: IconName = IconName::Folder;
/// The app's settings.
pub const APP_SETTINGS: IconName = IconName::Settings;
/// The command log.
pub const COMMAND_LOG: IconName = IconName::SquareTerminal;
/// The built-in terminal.
pub const TERMINAL: IconName = IconName::Terminal;
/// More actions (the toolbar's overflow menu).
pub const MORE: IconName = IconName::Ellipsis;
/// Fold or unfold the left panel.
pub const FOLD_PANEL: IconName = IconName::PanelLeft;

// Git actions

/// Fetch from the remotes.
pub const FETCH: IconName = IconName::CloudDownload;
/// Pull.
pub const PULL: IconName = IconName::ArrowDownToLine;
/// Push.
pub const PUSH: IconName = IconName::ArrowUpFromLine;
/// Create a branch.
pub const NEW_BRANCH: IconName = IconName::GitBranchPlus;
pub const NEW_ISSUE: IconName = IconName::SquarePlus;
/// Add one to a left panel section, as New issue does.
pub const ADD_REMOTE: IconName = NEW_ISSUE;
/// Undo the last git action.
pub const UNDO: IconName = IconName::Undo2;
/// Redo it.
pub const REDO: IconName = IconName::Redo2;
/// The undo timeline: everything that happened, each with "Put it back".
pub const TIMELINE: IconName = IconName::RotateCcwClock;
/// The bell: notifications (N3b).
pub const NOTICES: IconName = IconName::Bell;
/// A stash, and stashing: the toolbar's Stash, the rail, the sidebar's Stashes section and rows,
/// a stash's ref label.
pub const STASH: IconName = IconName::Archive;
/// Pop a stash: the toolbar's Pop.
pub const STASH_POP: IconName = IconName::ArchiveRestore;
/// The hooks section.
pub const HOOKS: IconName = IconName::Workflow;

// Places and refs

/// On this computer: local branches (section, rail, ref labels).
pub const LOCAL: IconName = IconName::Laptop;
/// On a remote: the Remotes section and rail.
pub const REMOTE: IconName = IconName::Cloud;
/// A branch here and on its remote together (the delete dialog's "Local and origin").
pub const LOCAL_AND_REMOTE: IconName = IconName::MonitorCloud;
/// Not on any remote yet (a branch or tag never pushed).
pub const LOCAL_ONLY: IconName = IconName::CloudOff;
/// Commits waiting to be pushed.
pub const UNPUSHED: IconName = IconName::CloudUpload;
/// A tag.
pub const TAG: IconName = IconName::Tag;
/// A submodule.
pub const SUBMODULE: IconName = IconName::Package;
/// Locked (a worktree, an LFS file).
pub const LOCKED: IconName = IconName::Lock;
/// The graph column when it is too narrow for lanes.
pub const GRAPH: IconName = IconName::GitFork;
/// A quiet note that the app is saving work (large repository hints).
pub const QUICK: IconName = IconName::Zap;

// GitHub

/// Pull requests.
pub const PULL_REQUEST: IconName = IconName::GitPullRequest;
/// Issues.
pub const ISSUE: IconName = IconName::CircleDot;
/// The ACTIONS section: CI runs.
pub const ACTIONS: IconName = IconName::Server;
/// Move a flow's step up or down.
pub const STEP_UP: IconName = IconName::MoveUp;
pub const STEP_DOWN: IconName = IconName::MoveDown;
/// Start a CI run by hand.
pub const START_RUN: IconName = IconName::CirclePlay;
/// Sign in to GitHub, add an account.
pub const ADD_ACCOUNT: IconName = IconName::UserPlus;
/// Done, signed in.
pub const SIGNED_IN: IconName = IconName::CircleCheck;
/// A long command (fetch, pull, push) finished.
pub const DONE: IconName = SIGNED_IN;
/// Search: match upper and lower case exactly.
pub const MATCH_CASE: IconName = IconName::CaseSensitive;
/// Search: the text is a regular expression.
pub const REGEX: IconName = IconName::Regex;
/// Search: whole words only.
pub const WHOLE_WORD: IconName = IconName::Baseline;
/// Search and Find: go to the previous match.
pub const PREV_MATCH: IconName = IconName::ArrowUp;
/// Search and Find: go to the next match.
pub const NEXT_MATCH: IconName = IconName::ArrowDown;

// General

/// The chosen option among several (the welcome's theme previews).
pub const CHOSEN: IconName = IconName::Check;
/// The checked-out branch: the one chosen among the branches (its graph label).
pub const CURRENT: IconName = CHOSEN;
/// Copy to the clipboard (a link, a code, a command).
pub const COPY: IconName = IconName::Copy;
/// Open a page in the browser.
pub const OPEN_LINK: IconName = IconName::ExternalLink;
/// Check again, read again.
pub const REFRESH: IconName = IconName::RefreshCw;
/// Install a missing tool.
pub const DOWNLOAD: IconName = IconName::Download;
/// A problem the user can fix.
pub const WARNING: IconName = IconName::TriangleAlert;
/// What is new in an update.
pub const WHATS_NEW: IconName = IconName::Sparkles;
/// An AI action ("Write with AI", "Suggest names").
pub const AI: IconName = IconName::WandSparkles;
/// A closed and an open disclosure: "Details", a sidebar section, a folder in a tree.
pub const DISCLOSURE_CLOSED: IconName = IconName::ChevronRight;
pub const DISCLOSURE_OPEN: IconName = IconName::ChevronDown;
/// The caret that opens a split button's menu: the same "more below" as an open disclosure.
pub const MENU_CARET: IconName = DISCLOSURE_OPEN;

// Files in a change

pub const FILE_MODIFIED: IconName = IconName::FilePen;
pub const FILE_ADDED: IconName = IconName::FilePlus;
pub const FILE_DELETED: IconName = IconName::FileMinus;
pub const FILE_RENAMED: IconName = IconName::FileInput;
pub const FILE_CONFLICTED: IconName = IconName::FileX;
pub const FILE_UNCHANGED: IconName = IconName::File;

// The diff view's header (N2j)

/// Unified diff: old and new lines in one column.
pub const DIFF_UNIFIED: IconName = IconName::Rows2;
/// Split diff: old on the left, new on the right.
pub const DIFF_SPLIT: IconName = IconName::Columns2;
/// Highlight changed words.
pub const HIGHLIGHT_WORDS: IconName = IconName::WholeWord;
/// Highlight changed letters.
pub const HIGHLIGHT_LETTERS: IconName = IconName::CaseLower;
/// Highlight whole lines only.
pub const HIGHLIGHT_LINES: IconName = IconName::TextAlignStart;
/// Ignore whitespace.
pub const IGNORE_WHITESPACE: IconName = IconName::Space;
/// Long lines wrap in the diff.
pub const WRAP_LINES: IconName = IconName::TextWrap;
/// More whitespace options.
pub const WHITESPACE_MORE: IconName = IconName::SlidersHorizontal;
/// Show the whole file rather than only the changes.
pub const WHOLE_FILE: IconName = IconName::FileText;
/// Find text.
pub const FIND: IconName = IconName::Search;
/// Changed files as one list of paths (the detail pane's Path view).
pub const FILES_AS_PATHS: IconName = IconName::List;
/// A file list running from A to Z.
pub const SORT_A_Z: IconName = IconName::ArrowDownAZ;
/// A file list running from Z to A.
pub const SORT_Z_A: IconName = IconName::ArrowDownZA;
/// Changed files as a folder tree (the detail pane's Tree view).
pub const FILES_AS_TREE: IconName = IconName::ListTree;
/// Saved graph views (the graph header's Views menu).
pub const SAVED_VIEWS: IconName = IconName::Bookmark;
/// Close a pane.
pub const CLOSE: IconName = IconName::X;
/// Stage (a hunk, the selected lines).
pub const STAGE: IconName = IconName::Plus;
/// Unstage.
pub const UNSTAGE: IconName = IconName::Minus;
/// Discard changes in the working tree.
pub const DISCARD: IconName = IconName::RotateCcw;

// Playing a video in a file preview (P7b)

/// Play a video.
pub const PLAY: IconName = IconName::Play;
/// Pause a video.
pub const PAUSE: IconName = IconName::Pause;
/// The video's sound is on (a click mutes it).
pub const SOUND_ON: IconName = IconName::Volume2;
/// The video's sound is off (a click turns it on).
pub const SOUND_OFF: IconName = IconName::VolumeX;
/// Jump back a few seconds.
pub const REWIND: IconName = IconName::Rewind;
/// Jump forward a few seconds.
pub const FAST_FORWARD: IconName = IconName::FastForward;

// Editing a file in place (N2l)

/// Edit a file.
pub const EDIT: IconName = IconName::Pencil;
/// Save the edited file.
pub const SAVE: IconName = IconName::Save;
/// Open in another program (the external editor).
pub const OPEN_EXTERNAL: IconName = IconName::SquareArrowOutUpRight;
/// Back to the view the editor covers.
pub const BACK: IconName = IconName::ArrowLeft;

// Right-click menus (2026-12-16: every item has an icon)

/// Delete or drop something (a branch, a tag, a stash, a worktree, a commit).
pub const DELETE: IconName = IconName::Trash;
/// Rename.
pub const RENAME: IconName = IconName::TextCursorInput;
/// Check out, switch to.
pub const CHECKOUT: IconName = IconName::LogIn;
/// Merge.
pub const MERGE: IconName = IconName::GitMerge;
/// Rebase, and the Rebase submenu.
pub const REBASE: IconName = IconName::GitPullRequestArrow;
/// Compare two versions, and the Compare submenu.
pub const COMPARE: IconName = IconName::GitCompare;
/// Reset a branch, and the Reset submenu.
pub const RESET: IconName = IconName::RotateCcwSquare;
/// Revert a commit.
pub const REVERT: IconName = IconName::UndoDot;
/// Cherry-pick.
pub const CHERRY_PICK: IconName = IconName::Cherry;
/// Bisect, and the Bisect submenu.
pub const BISECT: IconName = IconName::Bug;
/// A patch file, and the Patch submenu.
pub const PATCH: IconName = IconName::Bandage;
/// Squash or fix up commits.
pub const SQUASH: IconName = IconName::Combine;
/// Edit a commit's message.
pub const REWORD: IconName = IconName::PencilLine;
/// Move a commit up or down.
pub const MOVE: IconName = IconName::ArrowUpDown;
/// Pin a branch to the left panel's top, and unpin it.
pub const PIN: IconName = IconName::Pin;
pub const UNPIN: IconName = IconName::PinOff;
/// A branch's upstream.
pub const UPSTREAM: IconName = IconName::Link2;
/// Force push.
pub const FORCE_PUSH: IconName = IconName::Upload;
/// Show in the file manager.
pub const SHOW_IN_FOLDER: IconName = IconName::FolderSearch;
/// Open here (this tab).
pub const OPEN_HERE: IconName = IconName::Navigation;
/// Open in a new tab.
pub const OPEN_TAB: IconName = IconName::PanelTop;
/// Open in a new window.
pub const OPEN_WINDOW: IconName = IconName::AppWindow;
/// A file's or a line's history.
pub const HISTORY: IconName = IconName::GitCommitVertical;
/// Who changed each line (blame).
pub const BLAME: IconName = IconName::UserSearch;
/// Show in the graph, jump to.
pub const SHOW_IN_GRAPH: IconName = IconName::Crosshair;
/// Filter what the graph shows (show only, hide).
pub const FILTER: IconName = IconName::ListFilter;
/// Look at something (a stash, a commit's files).
pub const VIEW: IconName = IconName::Eye;
/// Apply a stash.
pub const STASH_APPLY: IconName = IconName::ClipboardPaste;
/// Ignore a file.
pub const IGNORE: IconName = IconName::EyeOff;
/// Unlock (a worktree, an LFS file).
pub const UNLOCKED: IconName = IconName::Unlink;
/// Copy a repository to your own account.
pub const FORK: IconName = IconName::CopyPlus;
/// A stack of branches.
pub const STACK: IconName = IconName::Layers;
/// A comment.
pub const COMMENT: IconName = IconName::MessageSquarePlus;
/// Answer a comment.
pub const REPLY: IconName = IconName::Reply;
/// Suggest a change in a review.
pub const SUGGEST: IconName = IconName::MessageSquareDiff;
/// "What happened here?"
pub const WHY: IconName = IconName::MessageCircleQuestionMark;
/// Forget what is gone (prune).
pub const PRUNE: IconName = IconName::Scissors;
/// Any other menu action: a menu item with no picture of its own.
pub const ACTION: IconName = IconName::Dot;

/// The icon of a right-click menu item, from its words (their English, whatever the
/// language): one rule per meaning, the most specific first. Every item goes through
/// `ui::menus::item`, so no item is left without one.
pub fn for_menu(label: &str) -> IconName {
    let l = crate::app::i18n::english(label).to_lowercase();
    let has = |w: &str| l.contains(w);
    const RULES: &[(&[&str], IconName)] = &[
        (&["copy"], COPY),
        (&["ci run", "run a program"], START_RUN),
        (&["unpin"], UNPIN),
        (&["pin "], PIN),
        (&["force push", "force-push"], FORCE_PUSH),
        (&["delete", "remove", "drop"], DELETE),
        (&["discard"], DISCARD),
        (&["rename", "alias"], RENAME),
        (&["reset"], RESET),
        (&["revert"], REVERT),
        (&["cherry"], CHERRY_PICK),
        (
            &["bisect", "mark good", "mark bad", "as good", "as bad"],
            BISECT,
        ),
        (&["patch"], PATCH),
        (&["squash", "fixup", "fix up"], SQUASH),
        (&["move "], MOVE),
        (&["message", "reword"], REWORD),
        (&["rebase"], REBASE),
        (&["merge"], MERGE),
        (&["compare", "differences"], COMPARE),
        (&["what happened", "why"], WHY),
        (&["worktree"], WORKTREE),
        // Before "tag", which "stage" holds.
        (&["unstage"], UNSTAGE),
        (&["stage"], STAGE),
        (&["tag"], TAG),
        (
            &["pull request", "change request", "merge request"],
            PULL_REQUEST,
        ),
        (&["comment"], COMMENT),
        (&["suggest"], SUGGEST),
        (&["fast-forward"], FAST_FORWARD),
        (&["stack"], STACK),
        (&["pop"], STASH_POP),
        (&["apply"], STASH_APPLY),
        (&["stash"], STASH),
        (&["push"], PUSH),
        (&["pull"], PULL),
        (&["fork"], FORK),
        (&["fetch"], FETCH),
        (&["check out", "checkout", "switch"], CHECKOUT),
        (&["upstream", "track"], UPSTREAM),
        (&["create branch", "new branch", "branch here"], NEW_BRANCH),
        (&["history"], HISTORY),
        (&["blame", "who changed"], BLAME),
        (&["browser", "github", "on the web", "link"], OPEN_LINK),
        (&["new window"], OPEN_WINDOW),
        (&["new tab"], OPEN_TAB),
        (&["folder", "explorer", "finder"], SHOW_IN_FOLDER),
        (&["external", "editor", "open with"], OPEN_EXTERNAL),
        (&["edit"], EDIT),
        (&["graph", "jump"], SHOW_IN_GRAPH),
        (
            &["only", "hide", "show ", "filter", "first parent", "merges"],
            FILTER,
        ),
        (&["ignore"], IGNORE),
        (&["unlock"], UNLOCKED),
        (&["lock"], LOCKED),
        (&["submodule", "update"], SUBMODULE),
        (&["prune"], PRUNE),
        (&["browse", "view", "files at"], VIEW),
        (&["with ai", "explain"], AI),
        (&["open"], OPEN_HERE),
        (&["save"], SAVE),
        (&["close"], CLOSE),
    ];
    RULES
        .iter()
        .find(|(words, _)| words.iter().any(|w| has(w)))
        .map_or(ACTION, |(_, icon)| *icon)
}

/// [`for_menu`] as a drawable icon (a submenu's).
pub fn menu_icon(label: &str) -> Icon {
    Icon::new(for_menu(label))
}

#[cfg(test)]
mod tests {
    use gpui_kit::AssetSource;
    use gpui_kit::assets::IconName;

    /// Every picture this map names is built in: a missing one would draw as an empty space.
    #[test]
    fn every_icon_the_app_names_is_built_in() {
        let mut checked = 0;
        for part in include_str!("icons.rs").split(": IconName = IconName::") {
            let name = part.split(';').next().unwrap_or_default();
            let Some(icon) = IconName::ALL.iter().find(|i| format!("{i:?}") == name) else {
                continue;
            };
            let picture = super::super::app_icons::AppIcons.load(&icon.path());
            assert!(
                matches!(&picture, Ok(Some(p)) if p.starts_with(b"<svg")),
                "add {name} to the list in ui/app_icons.rs"
            );
            checked += 1;
        }
        let named = include_str!("icons.rs").matches(": IconName = IconName::");
        // One of the matches is this test's own words, twice.
        assert_eq!(checked, named.count() - 2);
    }
}
