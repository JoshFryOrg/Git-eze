//! Icons that stand for one thing everywhere, so every surface shows the same picture.

use gpui_kit::assets::IconName;

/// A worktree: a pine tree, which reads as a tree at small sizes where the round one looks like a bell (maintainer's request, 2026-12-15). Sidebar section and rows, the graph's
/// "checked out in another worktree" mark, worktree tabs, and the worktree menu items.
pub const WORKTREE: IconName = IconName::TreePine;

/// Open a repository from a folder: the toolbar's Open, the welcome and the empty window.
pub const OPEN_REPO: IconName = IconName::FolderOpen;

/// Clone a repository: the toolbar's Clone, the welcome and the empty window.
pub const CLONE: IconName = IconName::FolderDown;

/// The chosen option among several (the welcome's theme previews).
pub const CHOSEN: IconName = IconName::Check;

/// A repository in a list (the welcome's and the empty window's recent repositories).
pub const REPO: IconName = IconName::Folder;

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
/// Done, signed in.
pub const SIGNED_IN: IconName = IconName::CircleCheck;
/// A closed and an open "Details" disclosure.
pub const DISCLOSURE_CLOSED: IconName = IconName::ChevronRight;
pub const DISCLOSURE_OPEN: IconName = IconName::ChevronDown;
/// Sign in to GitHub, add an account.
pub const ADD_ACCOUNT: IconName = IconName::UserPlus;
