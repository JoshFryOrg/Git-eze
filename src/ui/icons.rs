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

// ---- Sizes ------------------------------------------------------------------------------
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

// ---- Repositories and windows -------------------------------------------------------------

/// A worktree: a pine tree, which reads as a tree at small sizes where the round one looks like
/// a bell (maintainer's request, 2026-12-15). Sidebar section and rows, the graph's "checked out
/// in another worktree" mark, worktree tabs, and the worktree menu items.
pub const WORKTREE: IconName = IconName::TreePine;
/// Open a repository from a folder: the toolbar's Open, its overflow menu, the welcome and the
/// empty window. Nothing else shows an open folder.
pub const OPEN_REPO: IconName = IconName::FolderOpen;
/// Clone a repository: the toolbar's Clone, the welcome and the empty window.
pub const CLONE: IconName = IconName::FolderDown;
/// A repository in a list (the welcome's and the empty window's recent repositories).
pub const REPO: IconName = IconName::FolderGit2;
/// A folder in a file tree (open or closed: the chevron beside it says which).
pub const FOLDER: IconName = IconName::Folder;
/// This repository's settings (the toolbar's Repo).
pub const REPO_SETTINGS: IconName = IconName::FolderCog;
/// The app's settings.
pub const APP_SETTINGS: IconName = IconName::Settings;
/// The command log.
pub const COMMAND_LOG: IconName = IconName::SquareTerminal;
/// More actions (the toolbar's overflow menu).
pub const MORE: IconName = IconName::Ellipsis;
/// Fold or unfold the left panel.
pub const FOLD_PANEL: IconName = IconName::PanelLeft;

// ---- Git actions --------------------------------------------------------------------------

/// Fetch from the remotes.
pub const FETCH: IconName = IconName::CloudDownload;
/// Pull.
pub const PULL: IconName = IconName::ArrowDownToLine;
/// Push.
pub const PUSH: IconName = IconName::ArrowUpFromLine;
/// Create a branch.
pub const NEW_BRANCH: IconName = IconName::GitBranchPlus;
/// Undo the last git action.
pub const UNDO: IconName = IconName::Undo2;
/// Redo it.
pub const REDO: IconName = IconName::Redo2;
/// A stash, and stashing: the toolbar's Stash, the rail, the sidebar's Stashes section and rows,
/// a stash's ref label, and the stash menu's Stash item.
pub const STASH: IconName = IconName::Archive;
/// Pop a stash: the toolbar's Pop and the stash menu's Pop and Apply items.
pub const STASH_POP: IconName = IconName::ArchiveRestore;
/// The hooks section.
pub const HOOKS: IconName = IconName::Workflow;

// ---- Places and refs ----------------------------------------------------------------------

/// On this computer: local branches (section, rail, ref labels).
pub const LOCAL: IconName = IconName::Laptop;
/// On a remote: the Remotes section and rail.
pub const REMOTE: IconName = IconName::Cloud;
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

// ---- GitHub -------------------------------------------------------------------------------

/// Pull requests.
pub const PULL_REQUEST: IconName = IconName::GitPullRequest;
/// Issues.
pub const ISSUE: IconName = IconName::CircleDot;
/// Sign in to GitHub, add an account.
pub const ADD_ACCOUNT: IconName = IconName::UserPlus;
/// Done, signed in.
pub const SIGNED_IN: IconName = IconName::CircleCheck;

// ---- General ------------------------------------------------------------------------------

/// The chosen option among several (the welcome's theme previews).
pub const CHOSEN: IconName = IconName::Check;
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
/// A closed and an open disclosure: "Details", a sidebar section, a folder in a tree.
pub const DISCLOSURE_CLOSED: IconName = IconName::ChevronRight;
pub const DISCLOSURE_OPEN: IconName = IconName::ChevronDown;
/// The caret that opens a split button's menu: the same "more below" as an open disclosure.
pub const MENU_CARET: IconName = DISCLOSURE_OPEN;

// ---- Files in a change --------------------------------------------------------------------

pub const FILE_MODIFIED: IconName = IconName::FilePen;
pub const FILE_ADDED: IconName = IconName::FilePlus;
pub const FILE_DELETED: IconName = IconName::FileMinus;
pub const FILE_RENAMED: IconName = IconName::FileInput;
pub const FILE_CONFLICTED: IconName = IconName::FileX;
pub const FILE_UNCHANGED: IconName = IconName::File;
