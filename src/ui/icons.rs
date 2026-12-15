//! Icons that stand for one thing everywhere, so every surface shows the same picture.

use gpui_kit::assets::IconName;

/// A worktree: a pine tree, which reads as a tree at small sizes where the round one looks like a bell (maintainer's request, 2026-12-15). Sidebar section and rows, the graph's
/// "checked out in another worktree" mark, worktree tabs, and the worktree menu items.
pub const WORKTREE: IconName = IconName::TreePine;

/// Open a repository from a folder: the toolbar's Open, the welcome and the empty window.
pub const OPEN_REPO: IconName = IconName::FolderOpen;

/// Clone a repository: the toolbar's Clone, the welcome and the empty window.
pub const CLONE: IconName = IconName::FolderDown;

/// Sign in to GitHub.
pub const SIGN_IN: IconName = IconName::LogIn;

/// Install a missing program (git, gh).
pub const INSTALL: IconName = IconName::Download;

/// The chosen option among several (the welcome's theme previews).
pub const CHOSEN: IconName = IconName::Check;

/// A repository in a list (the welcome's and the empty window's recent repositories).
pub const REPO: IconName = IconName::Folder;
