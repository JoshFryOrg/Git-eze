//! Every word the UI shows, in one place so translation can be added later. English only in v1.

mod activity;
mod features;
mod flows;
mod net;
mod polish;
mod previews;
mod reviews;
mod runs;
mod split;
mod terminal;
pub use activity::*;
pub use features::*;
pub use flows::*;
pub use net::*;
pub use polish::*;
pub use previews::*;
pub use reviews::*;
pub use runs::*;
pub use split::*;
pub use terminal::*;

pub const APP_NAME: &str = "Git-eze";
pub const OPEN_REPO: &str = "Open repository…";
pub const OPEN_PROMPT: &str = "Choose a Git repository";
pub const RECENT: &str = "Recent";
pub const REFRESH: &str = "Refresh";
pub const TAGS: &str = "Tags";
pub const STAGED: &str = "Staged";
pub const UNSTAGED: &str = "Unstaged";
pub const CLEAN: &str = "Nothing to commit: the working tree is clean.";
pub const COMMAND_LOG: &str = "Command log";
pub const SHOW_LOG: &str = "Show command log";
pub const HIDE_LOG: &str = "Hide command log";
pub const DETACHED: &str = "not on a branch";
pub const LOADING: &str = "Loading…";
pub const OPENING_REPO: &str = "Opening the repository…";
pub const LOADING_MORE: &str = "Loading more commits…";
pub const NO_COMMITS: &str = "No commits yet.";
pub const COMMIT: &str = "Commit";
pub const PARENTS: &str = "Parents";
pub const CO_AUTHORS: &str = "Co-authors";
pub const EOL_ONLY_TO_LF: &str = "Only the line endings changed: Windows endings (CRLF) became Unix ones (LF). The text is the same.";
pub const EOL_ONLY_TO_CRLF: &str = "Only the line endings changed: Unix endings (LF) became Windows ones (CRLF). The text is the same.";
pub const EOL_ONLY_MIXED: &str =
    "Only the line endings changed, between Windows (CRLF) and Unix (LF). The text is the same.";
pub const COPY_SHA: &str = "Copy commit id";
/// The detail pane's copy button: its copy icon says what a click does.
pub const CONFLICTED: &str = "Conflicted";
pub const SPEEDING_UP: &str = "Speeding up history for this repository…";
pub const SPED_UP: &str = "History will now load faster";
pub const SET_AUTO_COMMIT_GRAPH: &str = "Speed up large repositories automatically";
pub const SLOW_GRAPH: &str = "History loads slowly in this repository. Speeding it up saves a small lookup file inside the repository; nothing else changes.";
pub const SPEED_UP: &str = "Speed up";
pub const SPEED_UP_TIP: &str = "Runs git commit-graph write --reachable (shown in the command log)";
pub const COPY_SHORT_SHA: &str = "Copy short commit id";
pub const COPY_SUBJECT: &str = "Copy commit message";
pub const CHANGED_FILES: &str = "Changed files";
/// The right panel with several commits picked (Ctrl+click, Shift+click): "3 commits selected".
pub const PICKED_SELECTED: &str = "commits selected";
pub const PICKED_SHOWING: &str = "Showing their changes together, oldest to newest";
pub const PICKED_GAPS: &str = "Includes the commits between them";
pub const PICKED_ONE: &str = "Clear selection";
pub const PICKED_MORE: &str = "more";
pub const PICKED_CARD_TIP: &str = "Show just this commit";
pub const ALL_FILES: &str = "All files";
pub const FILES_CHANGED_ONLY: &str = "Changed";
pub const FILES_ALL: &str = "All files";
pub const COL_REFS: &str = "Branch / Tag";
pub const COL_GRAPH: &str = "Graph";
pub const COL_MESSAGE: &str = "Commit message";
pub const COL_AUTHOR: &str = "Author";
pub const COL_DATE: &str = "Date / Time";
pub const COL_SHA: &str = "SHA";
pub const COLUMNS_MENU: &str = "Columns";
pub const TOOLBAR_MORE: &str = "More";
pub const MORE_MENU: &str = "More";
/// Right-click submenus grouping related actions (2026-12-16).
pub const REBASE_SUBMENU: &str = "Rewrite (rebase)";
pub const COMPARE_SUBMENU: &str = "Compare";
pub const TAG_SUBMENU: &str = "Tag";
pub const PATCH_SUBMENU: &str = "Patch";
pub const BISECT_SUBMENU: &str = "Bisect";
pub const COPY_SUBMENU: &str = "Copy";
pub const OPEN_SUBMENU: &str = "Open";
pub const IGNORE_SUBMENU: &str = "Ignore";
pub const CMD_TOGGLE_SIDEBAR: &str = "Show or fold the left panel";
pub const CMD_COLLAPSE_SECTIONS: &str = "Collapse all left panel sections";
pub const CMD_EXPAND_SECTIONS: &str = "Expand all left panel sections";
pub const CMD_COLLAPSE_FOLDERS: &str = "Collapse all folders";
pub const CMD_EXPAND_FOLDERS: &str = "Expand all folders";
pub const FILES_ALL_TIP: &str =
    "Every file in the repository at this commit; click one to see its content";
pub const PATH_VIEW: &str = "Path";
pub const TREE_VIEW: &str = "Tree";
pub const CLOSE: &str = "Close";
pub const NO_DIFF: &str = "No changes to show (binary file, or only a mode change).";
pub const UNSTAGED_FILES: &str = "Unstaged Files";
pub const STAGED_FILES: &str = "Staged Files";
pub const STAGE_ALL: &str = "Stage all changes";
pub const UNSTAGE_ALL: &str = "Unstage all";
pub const STAGE: &str = "Stage";
pub const UNSTAGE: &str = "Unstage";
pub const DISCARD: &str = "Discard changes";
pub const DISCARD_TITLE: &str = "Discard changes?";
pub const DISCARD_FILE: &str =
    "The file goes back to how it was. You can undo this for 30 days, in the Timeline.";
pub const DISCARD_HUNK_TITLE: &str = "Discard these lines?";
pub const DISCARD_HUNK: &str = "The selected changes will be removed from the file. You can undo this for 30 days, in the Timeline.";
pub const CANCEL: &str = "Cancel";
pub const IGNORE_FILE: &str = "Add file to .gitignore";
pub const IGNORE_FOLDER: &str = "Add folder to .gitignore";
pub const IGNORE_EXT: &str = "Add all files of this type to .gitignore";
pub const COPY_PATH: &str = "Copy path";
pub const OPEN_FILE: &str = "Open file";
pub const SHOW_IN_FOLDER: &str = "Show in folder";
pub const STAGE_HUNK: &str = "Stage";
pub const UNSTAGE_HUNK: &str = "Unstage";
pub const DISCARD_HUNK_BTN: &str = "Discard";
pub const HUNK_LINE: &str = "Line";
pub const HUNK_LINES: &str = "Lines";
pub const HUNK_REMOVED: &str = "Lines removed near line";
pub const STAGE_LINES: &str = "Stage selected lines";
pub const UNSTAGE_LINES: &str = "Unstage selected lines";
pub const DISCARD_LINES: &str = "Discard selected lines";
pub const SELECT_LINES_HINT: &str = "Select lines by dragging over them.";
pub const WHITESPACE_MORE_TIP: &str = "More ways to hide whitespace changes";
pub const IGNORE_SPACE_CHANGE: &str = "Ignore changes in the amount of space";
pub const IGNORE_BLANK_LINES: &str = "Ignore added or removed blank lines";
pub const IGNORE_CR_AT_EOL: &str = "Ignore Windows line endings (CR)";
pub const STAGING_OFF_WHITESPACE: &str = "Staging by line or hunk is off while whitespace is hidden. Stage the whole file, or show whitespace.";
pub const COPY_LINES: &str = "Copy selected lines";
pub const SUMMARY: &str = "Summary";
pub const DESCRIPTION: &str = "Description";
pub const AMEND: &str = "Amend the last commit";
pub const SKIP_HOOKS: &str = "Skip checks before commit";
pub const SKIP_HOOKS_TIP: &str =
    "Commits without running this repository's commit checks (git commit --no-verify).";
pub const COMMIT_OPTIONS: &str = "Options";
pub const AMEND_BTN: &str = "Amend commit";
pub const STASH_FILE: &str = "Set this file aside (stash)";
pub const OPEN_DIFF_TOOL: &str = "Open in external diff tool";
pub const CREATE_FILE_PATCH: &str = "Create patch from file changes";
pub const DELETE_FILE_TITLE: &str = "Delete this file?";
pub const DELETE_FILE_BODY: &str =
    "It is removed from the folder. A file git has never seen cannot be brought back.";
pub const COMMIT_AND_PUSH: &str = "Commit and push";
pub const COMMIT_MESSAGE: &str = "Commit message";
pub const BOX_COMMIT: &str = "Commit";
pub const BOX_STASH: &str = "Stash";
pub const STASH_CHANGES: &str = "Set changes aside (stash)";
pub const NEED_SUMMARY: &str = "Write a summary first.";
pub const NOTHING_STAGED: &str =
    "Nothing is staged. Stage some changes, or use Stage all and commit.";
/// Above a commit's details while the working tree has changes: "1 file change in working directory".
pub const CONFLICT_TITLE: &str = "Stage a file with conflict markers?";
pub const CONFLICT_DESC: &str =
    "These files still contain conflict markers (<<<<<<<, =======, >>>>>>>):";
pub const STAGE_ANYWAY: &str = "Stage anyway";
pub const WORKING: &str = "Working…";
pub const LOCAL: &str = "Local";
pub const REMOTE: &str = "Remote";
pub const GONE: &str = "gone";
pub const ADD_REMOTE_TITLE: &str = "Add a remote";
pub const ADD_REMOTE: &str = "Add";
pub const REMOVE: &str = "Remove";
pub const REMOTE_ADDRESS: &str = "Address (https://… or git@…)";
pub const REMOTE_NAME: &str = "Name";
pub const REMOTE_NEEDS_ADDRESS: &str = "Paste the repository's address first.";
pub const REMOTE_NEEDS_NAME: &str = "Give it a name first.";
pub const REMOTE_UNKNOWN: &str = "There is no remote with that name.";
pub const NO_REMOTES: &str = "This repository has no remotes.";
pub const REMOVE_REMOTE_MENU: &str = "Remove remote…";
pub const REMOVE_REMOTE_TITLE: &str = "Remove remote?";
pub const REMOVE_REMOTE_DESC: &str = "This repository will no longer be connected to";
pub const REMOVE_REMOTE_KEEPS: &str =
    "Nothing on the server is deleted, and your own branches stay.";
pub const FETCH: &str = "Fetch";
pub const PULL: &str = "Pull";
pub const PUSH: &str = "Push";
pub const BRANCH: &str = "Branch";
pub const CLONE: &str = "Clone";
pub const CLONE_MENU: &str = "Clone…";
pub const REMOTE_CHECKOUT_TITLE: &str = "Your branch has its own commits";
/// "main has 1 commit that isn't on origin/main." The count's words come from
/// `remote_checkout_desc`.
pub const REMOTE_CHECKOUT_ONE: &str = "commit that isn't on";
pub const REMOTE_CHECKOUT_MANY: &str = "commits that aren't on";
pub const REMOTE_CHECKOUT_THEIRS_ONE: &str = "has 1 commit you don't have.";
pub const REMOTE_CHECKOUT_THEIRS_MANY: &str = "commits you don't have.";
pub const REMOTE_CHECKOUT_RESET_NOTE: &str =
    "Resetting keeps a backup of your commits in the Timeline.";
pub const REMOTE_CHECKOUT_KEEP_A: &str = "Switch to";
pub const REMOTE_CHECKOUT_KEEP_B: &str = "as it is";
pub const REMOTE_CHECKOUT_RESET_A: &str = "Replace with";
pub const REMOTE_CHECKOUT_RESET_B: &str = "to";
pub const SWITCH_BLOCKED_TITLE: &str = "What about your uncommitted changes?";
pub const SWITCH_BLOCKED_DESC: &str = "Some of the files you changed are different there.";
pub const SWITCH_BRING: &str = "Bring my changes";
pub const SWITCH_LEAVE: &str = "Set them aside (stash)";
pub const SWITCH_LEFT: &str = "Your changes are set aside (stash). Find them in the sidebar.";
pub const SWITCH_CLASHED: &str = "Switched, but some of your changes didn't fit there. Sort out the files marked as conflicts. All your changes are also still set aside (stash).";
/// Where the user was, when not on a branch.
pub const SWITCH_HERE: &str = "a commit";
/// The stash's message: "Moved from main to topic".
pub const STASH_MOVED: &str = "Moved from";
pub const STASH_MOVED_TO: &str = "to";
/// The stash's message: "Left on main".
pub const STASH_LEFT: &str = "Left on";
pub const NEW_REPO_MENU: &str = "New repository…";
/// The suggested folder name for a new repository.
pub const NEW_REPO_SUGGESTED: &str = "new-repository";
pub const NEW_REPO_TITLE: &str = "New repository";
pub const NEW_REPO_FOLDER: &str = "Folder";
pub const NEW_REPO_BRANCH: &str = "First branch";
pub const NEW_REPO_CREATE: &str = "Create";
pub const NEW_REPO_COMMIT_TITLE: &str = "Commit the files already here?";
pub const NEW_REPO_COMMIT_DESC: &str =
    "The folder already has files. A first commit saves them all as the start of the history.";
pub const NEW_REPO_COMMIT: &str = "Commit them";
pub const NEW_REPO_INITIAL_MESSAGE: &str = "Initial commit";
pub const PULL_FF: &str = "Merge (just catch up when you can)";
pub const PULL_FF_ONLY: &str = "Only catch up (never merge)";
pub const PULL_REBASE: &str = "Put my commits on top (rebase)";
pub const PULL_DIVERGED: &str = "Pull stopped: you and the server both have new commits. Choose Merge or Put my commits on top from the Pull menu.";
pub const FORCE_PUSH_MENU: &str = "Force push (with lease)…";
pub const FORCE_PUSH_TITLE: &str = "Force push?";
pub const FORCE_PUSH_DESC: &str = "This replaces the branch on the server with yours. It is refused if someone else pushed since you last fetched, or if you fetched their commits but never took them into your branch.";
pub const FORCE_PUSH: &str = "Force push";
pub const FETCHING: &str = "Fetching…";
pub const PULLING: &str = "Pulling…";
pub const PUSHING: &str = "Pushing…";
pub const FETCHED: &str = "Fetched";
pub const PULLED: &str = "Pulled";
pub const PUSHED: &str = "Pushed";
pub const COMMITTED_AND_PUSHED: &str = "Committed and pushed";
pub const DONE: &str = "Done";
pub const CLONING: &str = "Cloning…";
pub const DELETING_REMOTE_BRANCH: &str = "Deleting remote branch…";
pub const CANCELLED: &str = "Cancelled.";
pub const DISMISS: &str = "Dismiss";
pub const CHECKOUT: &str = "Switch to";
pub const CHECKOUT_TRACKING: &str = "Switch to (make a local branch)";
pub const CHECKOUT_DETACHED: &str = "Go to this commit (not on a branch)";
pub const DETACH_TITLE: &str = "Look at the project as it was then?";
pub const DETACH_DESC: &str = "Your files change to match this commit. You can look around and build, but anything you commit here won't be on a branch unless you start one.";
pub const CREATE_BRANCH_HERE: &str = "Create branch here…";
pub const CREATE_TAG_HERE: &str = "Create tag here…";
pub const CREATE_ANNOTATED_TAG_HERE: &str = "Create annotated tag here…";
pub const CREATE_BRANCH_TITLE: &str = "Create branch";
pub const CREATE_BRANCH: &str = "Create and switch to it";
pub const BRANCH_NAME: &str = "Branch name";
pub const CREATE_TAG_TITLE: &str = "Create tag";
pub const CREATE_ANNOTATED_TAG_TITLE: &str = "Create annotated tag";
pub const CREATE_TAG: &str = "Create tag";
pub const TAG_NAME: &str = "Tag name";
pub const TAG_MESSAGE: &str = "Message";
pub const NEED_TAG_MESSAGE: &str = "An annotated tag needs a message.";
pub const RENAME_MENU: &str = "Rename…";
pub const RENAME_BRANCH_TITLE: &str = "Rename branch";
pub const RENAME: &str = "Rename";
pub const DELETE: &str = "Delete";
pub const DELETE_BRANCH_MENU: &str = "Delete branch…";
pub const DELETE_BRANCH_TITLE: &str = "Delete branch?";
pub const DELETE_BRANCH_DESC: &str = "This deletes the local branch";
pub const FORCE_DELETE_TITLE: &str = "Delete an unmerged branch?";
pub const FORCE_DELETE: &str = "Delete anyway";
pub const DELETE_REMOTE_BRANCH_MENU: &str = "Delete from remote…";
pub const DELETE_REMOTE_BRANCH_TITLE: &str = "Delete remote branch?";
pub const DELETE_REMOTE_BRANCH_DESC: &str = "This deletes the branch on the remote for everyone:";
/// Delete a branch here, on its remote, or both (2026-12-16).
pub const DELETE_BRANCH_WHERE: &str = "Delete branch";
/// The same words as the left panel's sections: "Local", then the remote's own name.
pub const DEL_BOTH_JOIN: &str = "and";
pub const DEL_CHECKED_OUT_NOTE: &str =
    "You are on it here, so only the copy on the remote can be deleted.";
pub const DEL_CHECKED_OUT: &str =
    "is the branch you are on. Switch to another branch first, then delete it.";
pub const DEL_REMOTE_NOTE: &str = "The remote copy is deleted for everyone who uses it.";
pub const DEL_NOTHING_LOST: &str = "Every commit on it is also on another branch: nothing is lost.";
pub const DEL_AND_MORE: &str = "and more:";
pub const DELETING_BRANCH: &str = "Deleting branch…";
/// After a worktree is removed: its branch can go too.
pub const WT_DELETE_BRANCH_TOO: &str = "Delete its branch too…";
pub const WT_REMOVED: &str = "Worktree removed. Its branch stays:";
pub const SET_UPSTREAM_MENU: &str = "Choose where it syncs…";
pub const SET_UPSTREAM_TITLE: &str = "Choose where this branch syncs";
pub const SET_UPSTREAM: &str = "Save";
pub const UPSTREAM_NAME: &str =
    "Branch on the server it pushes to and pulls from (e.g. origin/main)";
pub const DELETE_TAG_MENU: &str = "Delete tag…";
pub const DELETE_TAG_TITLE: &str = "Delete tag?";
pub const DELETE_TAG_DESC: &str = "This deletes the local tag";
pub const PUSH_TAG: &str = "Push tag";
pub const COPY_BRANCH_NAME: &str = "Copy branch name";
pub const COPY_TAG_NAME: &str = "Copy tag name";
pub const CLONE_TITLE: &str = "Clone a repository";
pub const CLONE_URL: &str = "Address";
pub const CLONE_URL_HINT: &str = "https://github.com/owner/name";
pub const CLONE_SAVE_IN: &str = "Save in";
pub const CLONE_CHOOSE: &str = "Choose…";
pub const CLONE_INTO: &str = "Clones into";
pub const NOT_PUSHED: &str = "not pushed";
pub const LOCAL_ONLY: &str = "local only: not on the remote";

// History operations, undo and redo, stashes, patches, hooks
pub const RESET_MENU: &str = "Reset current branch to here";
pub const RESET_SOFT: &str = "Soft: keep all changes, staged";
pub const RESET_MIXED: &str = "Mixed: keep all changes, unstaged";
pub const RESET_HARD: &str = "Hard: discard all changes…";
pub const RESET_HARD_TITLE: &str = "Hard reset?";
pub const RESET_HARD_OK: &str = "Reset and discard";
pub const REVERT_MENU: &str = "Revert commit";
pub const CHERRY_PICK_MENU: &str = "Copy this commit to the current branch (cherry-pick)";
pub const EDIT_MESSAGE_MENU: &str = "Edit commit message…";
pub const EDIT_MESSAGE_TITLE: &str = "Edit commit message";
pub const EDIT_PUSHED_TITLE: &str = "Edit a pushed commit?";
pub const EDIT_PUSHED_DESC: &str = "This commit is already on the server. Changing its message rewrites it, so the branch will need a force push afterwards.";
pub const EDIT_ANYWAY: &str = "Edit anyway";
pub const SAVE: &str = "Save";
pub const DROP_MENU: &str = "Drop commit…";
pub const DROP_TITLE: &str = "Drop this commit?";
pub const DROP_DESC: &str = "Its changes leave the branch; the commits after it are rebuilt without them. Uncommitted work is set aside and put back. Commit:";
pub const DROP_PUSHED: &str =
    "It is already on the server, so the branch will need a force push afterwards.";
pub const DROP_OK: &str = "Drop commit";
pub const DROP_NOT_ON_BRANCH: &str =
    "Only a commit on the current branch can be dropped. Switch to its branch first.";
pub const DROP_ROOT: &str = "The first commit of a branch cannot be dropped.";
pub const DROP_MERGE: &str = "A merge commit cannot be dropped here. Use Revert commit instead.";
pub const DROP_MERGES_AFTER: &str =
    "There are merges after this commit, which a drop would flatten. Use Revert commit instead.";
pub const CREATE_PATCH_MENU: &str = "Save as patch file…";
pub const PATCH_SAVED: &str = "Patch saved to";
pub const APPLY_PATCH_MENU: &str = "Apply patch from file…";
pub const APPLY_PATCH_PROMPT: &str = "Choose a patch file";
pub const APPLY_PATCH_TITLE: &str = "Apply this patch?";
pub const APPLY_PATCH_COMMITS: &str =
    "It will be added as new commits on top of the current branch.";
pub const APPLY_PATCH_FILES: &str = "Its changes will be applied to your files and staged.";
pub const APPLY_PATCH_PROBLEM: &str =
    "It does not apply cleanly; conflicts will be marked in the files where possible. Git says:";
pub const APPLY: &str = "Apply";
pub const COMPARE_MENU: &str = "Compare with working directory";
pub const COMPARED_WITH_WORKTREE: &str = "Compared with working directory";
pub const NO_DIFFERENCES: &str = "No differences: the working directory matches this commit.";
pub const VS_WORKTREE: &str = "vs working directory";
pub const COPY_COMMIT_LINK: &str = "Copy link to commit on GitHub";
pub const COPY_BRANCH_LINK: &str = "Copy link to branch on GitHub";
pub const MERGE_INTO_CURRENT: &str = "Merge into current branch";
pub const REBASE_CURRENT_ONTO: &str = "Put the current branch's commits on top of this (rebase)";
/// The menu item that moves the current branch forward to `to`.
pub fn catch_up(current: &str, to: &str) -> String {
    format!("Catch {current} up to {to} (fast-forward)")
}
pub const CATCHING_UP: &str = "Catching up…";
pub const MERGING: &str = "Merging…";
pub const REBASING: &str = "Rewriting commits (rebase)…";
pub const STOPPED_FOR_CONFLICTS: &str = "Stopped for conflicts. Press Resolve to go through each file in conflict, then press Continue; or press Abort to go back to where you were.";
pub const IN_PROGRESS_MERGE: &str = "A merge is in progress.";
pub const IN_PROGRESS_CHERRY_PICK: &str = "Copying a commit (cherry-pick) is not finished.";
pub const IN_PROGRESS_REVERT: &str = "A revert is in progress.";
pub const IN_PROGRESS_REBASE: &str = "Rewriting commits (rebase) is not finished.";
pub const IN_PROGRESS_REBASE_STOPPED: &str =
    "Paused here so you can change this commit (amend it, or add commits), then press Continue.";
pub const REBASING_BRANCH: &str = "Rewriting";
pub const REBASE_COMMIT: &str = "commit";
pub const REBASE_OF: &str = "of";
pub const IN_PROGRESS_AM: &str = "Applying a patch is in progress.";
pub const CONTINUE: &str = "Continue";
pub const SKIP: &str = "Skip this commit";
pub const ABORT: &str = "Abort";
pub const ABORT_TITLE: &str = "Abort and go back?";
pub const ABORT_BODY: &str = "Everything resolved so far is thrown away, and the branch goes back to where it was before it started.";
pub const UNDO: &str = "Undo";
pub const REDO: &str = "Redo";
pub const UNDO_TIP: &str = "Undo";
pub const REDO_TIP: &str = "Redo";
pub const NOTHING_TO_UNDO: &str = "Nothing to undo";
pub const NOTHING_TO_REDO: &str = "Nothing to redo";
/// After "Undo:", before the file's path.
pub const UNDO_DISCARD: &str = "discard changes to";
pub const UNDO_INITIAL: &str = "Nothing to undo: this is the first commit";
pub const UNDO_UNKNOWN: &str = "Cannot undo this kind of action here:";
pub const UNDO_PUSHED: &str =
    "Cannot undo: it is already pushed. Undo never takes back a push; revert the commit instead.";
pub const STASH: &str = "Stash";
pub const POP: &str = "Pop";
pub const STASHES: &str = "Stashes";
pub const STASH_ALL: &str = "Set all changes aside, new files too";
pub const STASH_TRACKED: &str = "Set aside changes to files git knows only";
pub const STASH_WITH_MESSAGE: &str = "Set aside with a note…";
pub const STASH_TITLE: &str = "Set changes aside (stash)";
pub const STASH_MESSAGE: &str = "Note (optional)";
pub const NOTHING_TO_STASH: &str = "There are no changes to set aside.";
pub const STASH_APPLY: &str = "Bring these changes back, keep the copy";
pub const STASH_POP: &str = "Bring these changes back (pop)";
pub const STASH_DROP: &str = "Delete these set-aside changes…";
pub const STASH_DROP_TITLE: &str = "Delete set-aside changes?";
pub const STASH_DROP_DESC: &str = "These changes are thrown away for good. Set aside as:";
pub const STASH_VIEW: &str = "Show these changes";
pub const STASH_CONFLICT: &str = "Your set-aside changes came back with conflicts, and a copy is kept. Press Resolve to go through each file in conflict, then delete the copy when done.";
pub const COPY_STASH_NAME: &str = "Copy its name (stash)";
pub const HOOKS: &str = "Hooks";
pub const HOOKS_TIP: &str = "Git runs these hooks from";
pub const COMMITTING: &str = "Committing…";
pub const COMMITTING_AND_PUSHING: &str = "Committing and pushing…";
pub const HOOK_COMMIT_FAILED: &str = "The commit was stopped by a hook";
pub const HOOK_PUSH_FAILED: &str = "The push was stopped by the pre-push hook";
pub const HOOK_OUTPUT: &str = "Its output:";
pub const RETRY: &str = "Retry";
pub const SKIP_HOOKS_RETRY: &str = "Skip hooks and retry…";
pub const SKIP_HOOKS_TITLE: &str = "Skip hooks?";
pub const SKIP_HOOKS_DESC: &str = "This runs again without these checks:";
pub const SKIP_HOOKS_OK: &str = "Skip hooks and retry";

// Interactive rebase, and the rewrites built on it
pub const REBASE_FROM_HERE: &str = "Edit commits from here (rebase)…";
pub const REBASE_ONTO_INTERACTIVE: &str =
    "Put the current branch's commits on top of this, editing them (rebase)…";
pub const MOVE_UP_MENU: &str = "Move commit up";
pub const MOVE_DOWN_MENU: &str = "Move commit down";
pub const CHERRY_PICK_N: &str = "Copy selected commits to the current branch (cherry-pick)";
pub const SQUASH_N: &str = "Squash selected commits into one…";
pub const SQUASH_TITLE: &str = "Squash commits";
pub const SQUASH_OK: &str = "Squash";
pub const SQUASH_NOT_NEXT: &str = "Only commits next to each other on the current branch can be squashed. Select a run of commits without gaps, or use Edit commits from here.";
pub const REBASE_TITLE: &str = "Edit commits (rebase)";
pub const REBASE_ONTO: &str = "onto";
pub const REBASE_HELP: &str =
    "Newest at the top. Drag a row, or Alt+Up / Alt+Down, to move it; P R E S F D set the action.";
pub const REBASE_START: &str = "Start";
pub const REBASE_MESSAGE: &str = "Message";
pub const REBASE_MESSAGE_SQUASH: &str = "Message of the combined commit";
pub const REBASE_MOVE_UP: &str = "Move up (newer)";
pub const REBASE_MOVE_DOWN: &str = "Move down (older)";
pub const ACTION_PICK: &str = "Pick";
pub const ACTION_REWORD: &str = "Reword";
pub const ACTION_EDIT: &str = "Edit";
pub const ACTION_SQUASH: &str = "Squash";
pub const ACTION_FIXUP: &str = "Fixup";
pub const ACTION_DROP: &str = "Drop";
pub const ACTION_PICK_TIP: &str = "Keep the commit as it is";
pub const ACTION_REWORD_TIP: &str = "Keep the commit, with a new message (typed below)";
pub const ACTION_EDIT_TIP: &str = "Stop after this commit so you can change it";
pub const ACTION_SQUASH_TIP: &str = "Fold into the commit below, joining the messages";
pub const ACTION_FIXUP_TIP: &str = "Fold into the commit below, keeping only its message";
pub const ACTION_DROP_TIP: &str = "Remove the commit";
pub const REBASE_FOLDS_FIRST: &str = "The oldest kept commit cannot be squashed or fixed up: there is nothing below it to fold into. Pick it instead.";
pub const REBASE_ALL_DROPPED: &str =
    "Every commit is dropped. To remove them all, use Reset current branch to here instead.";
pub const REBASE_EMPTY_MESSAGE: &str = "A reworded or combined commit needs a message.";
pub const REBASE_NOT_ON_BRANCH: &str =
    "That commit is not on the current branch. Switch to its branch first.";
pub const REBASE_MERGES_TITLE: &str = "Keep the merges?";
pub const REBASE_KEEP_MERGES: &str = "Keep the merges where they are";
pub const REBASE_FLATTEN: &str = "Flatten them into a straight line, and edit the list";
/// "There is 1 merge commit in these commits." / "There are 3 ..."
pub fn rebase_merges_found(n: usize) -> String {
    if n == 1 {
        "There is 1 merge commit in these commits.".into()
    } else {
        format!("There are {n} merge commits in these commits.")
    }
}
pub const REBASE_MERGES: &str = "There are merge commits here, which editing would flatten. Pick a later starting commit, or merge instead.";
pub const REBASE_NOTHING: &str = "There are no commits after this one to edit.";
pub const REBASE_PUSHED: &str = "Some of these commits are already on the server, so the branch will need a force push afterwards.";
pub const REBASE_DIRTY: &str = "Your uncommitted changes are set aside first and put back after.";
pub const REBASE_CONFIRM_TITLE: &str = "Rewrite these commits?";
pub const REBASE_CONFIRM_OK: &str = "Rewrite";
pub const REBASE_IN_PROGRESS: &str =
    "A merge, rewrite (rebase) or copied commit is not finished. Finish it or press Abort first.";

// Conflicts
pub const NEED_YOU_ONE: &str = "1 file needs you.";
pub const NEED_YOU_MANY: &str = "files need you.";
pub const ALL_RESOLVED: &str =
    "Every conflict is resolved. Press Continue to finish, or Abort to go back.";
pub const STASH_CONFLICTS: &str = "Your set-aside changes came back with conflicts.";
pub const RESOLVE_NEXT: &str = "Resolve";
pub const RESOLVE: &str = "Resolve";
pub const RESOLVED_HERE: &str = "Resolved";
pub const REOPEN_CONFLICT: &str = "Put back in conflict…";
pub const REOPEN_TITLE: &str = "Put this file back in conflict?";
pub const REOPEN_DESC: &str = "The file goes back to its conflict markers, and what you chose for it is replaced. Nothing else changes.";
pub const REOPEN_OK: &str = "Put back in conflict";
pub const MARK_RESOLVED: &str = "Mark resolved";
pub const CONFLICTS_LEFT_ONE: &str = "1 conflict left";
pub const CONFLICTS_LEFT_MANY: &str = "conflicts left";
pub const NO_CONFLICTS_LEFT: &str = "No conflicts left";
pub const PREV_CONFLICT: &str = "↑ Previous";
pub const NEXT_CONFLICT: &str = "↓ Next";
pub const CONFLICT_N_OF: &str = "of";
pub const CONFLICT_WORD: &str = "Conflict";
pub const TAKE_OURS: &str = "Keep current";
pub const TAKE_THEIRS: &str = "Take incoming";
pub const TAKE_BOTH_OURS_FIRST: &str = "Keep both";
pub const TAKE_BOTH_THEIRS_FIRST: &str = "Keep both, incoming first";
pub const TAKE_OURS_FILE: &str = "Keep the whole current file";
pub const TAKE_THEIRS_FILE: &str = "Take the whole incoming file";
pub const TAKE_FILE_TIP: &str =
    "Replaces the whole file with that side's version and marks it resolved.";
pub const OPEN_MERGE_TOOL: &str = "Open in merge tool";
pub const MERGE_TOOL_TIP: &str = "Opens the merge tool chosen in your git settings";
pub const SAVE_RESOLVED: &str = "Save and mark resolved";
pub const CONFLICT_NOTHING: &str = "(nothing)";
pub const CONFLICT_MORE_LINES: &str = "more lines";
pub const CONFLICTS_ALL_CHOSEN: &str =
    "Every conflict in this file has a choice. Save to mark it resolved.";
pub const MARKERS_LEFT_TITLE: &str = "Conflict markers are still in this file";
pub const MARKERS_LEFT_DESC: &str = "Some conflicts are not resolved yet (lines starting <<<<<<<, ======= or >>>>>>>). Save the file as it is and leave it in conflict?";
pub const SAVE_ANYWAY: &str = "Save, still in conflict";
pub const OURS: &str = "Current";
pub const THEIRS: &str = "Incoming";
pub const RESULT_EDITABLE: &str = "Result (you can type here)";
pub const RESULT_READONLY: &str =
    "Result (this file is not UTF-8 text, so it is changed only by the buttons)";
pub const BASE_SHOWN: &str = "The common ancestor is shown between ||||||| and =======.";
pub const CURRENT_BRANCH: &str = "current branch";
pub const REBASE_OURS: &str = "the branch your commits go on top of";
pub const REBASE_THEIRS: &str = "your commit";
pub const STASH_THEIRS: &str = "set-aside changes";
pub const INCOMING: &str = "incoming changes";
pub const DELETED_BY_US: &str =
    "was deleted on our side and changed on theirs. Keep their changed file, or delete it?";
pub const DELETED_BY_THEM: &str =
    "was deleted on their side and changed on ours. Keep our changed file, or delete it?";
pub const ADDED_BY_US: &str = "exists only on our side. This usually means the file was renamed on one side and changed or renamed differently on the other. Keep it, or delete it?";
pub const ADDED_BY_THEM: &str = "exists only on their side. This usually means the file was renamed on one side and changed or renamed differently on the other. Keep it, or delete it?";
pub const BOTH_DELETED: &str = "was removed on both sides (each side renamed it to something different; the new names are in the list). Confirm it is deleted.";
pub const BINARY_CONFLICT: &str =
    "is a binary file, so it cannot be merged line by line. Pick the side to keep.";
pub const SUBMODULE_CONFLICT: &str =
    "is a submodule that points at a different commit on each side. Pick the commit to keep.";
pub const KEEP_FILE: &str = "Keep the file";
pub const DELETE_FILE: &str = "Delete the file";
pub const CONFIRM_DELETED: &str = "Confirm deleted";
pub const TAKE_OURS_COMMIT: &str = "Keep current commit";
pub const TAKE_THEIRS_COMMIT: &str = "Take incoming commit";
pub const SUBMODULE_NOTE: &str = "The submodule's own folder is not changed. Update the submodule afterwards if you need its files.";

// GitHub
pub const PULL_REQUESTS: &str = "Pull requests";
pub const ISSUES: &str = "Issues";
/// The left panel's section of CI runs on the checked-out commit.
pub const ACTIONS: &str = "Actions";
pub const PR_ASSIGNED: &str = "Assigned to you";
pub const PR_REVIEW: &str = "Review requested from you";
pub const PR_ALL: &str = "All";
pub const PR_ASSIGNED_TIP: &str = "Pull requests assigned to you";
pub const PR_REVIEW_TIP: &str = "Pull requests where your review is asked for by name (requests to one of your teams are shown under All)";
pub const PR_ALL_TIP: &str = "Every open pull request";
pub const CMD_PR_ASSIGNED: &str = "Pull requests: assigned to you";
pub const CMD_PR_REVIEW: &str = "Pull requests: review requested from you";
pub const CMD_PR_ALL: &str = "Pull requests: all";
pub const PIN_TO_LEFT: &str = "Pin to left";
pub const NO_PRS: &str = "No open pull requests here.";
pub const NO_ISSUES: &str = "No open issues.";
pub const GH_LOADING: &str = "Asking GitHub through gh…";
pub const GH_MISSING: &str =
    "Pull requests need the GitHub CLI. Install it from cli.github.com, then click Check again.";
pub const GH_SIGNED_OUT: &str = "Sign in to GitHub to see pull requests.";
pub const GH_NOT_GITHUB: &str =
    "This repository's origin is not on GitHub, so there are no pull requests to show.";
pub const GH_CHECK_AGAIN: &str = "Check again";
pub const GH_RATE_LIMITED: &str = "GitHub's rate limit was reached. Git-eze waits before asking again; what you see may be out of date.";
pub const GH_REFRESH_TIP: &str = "Read pull requests, issues and checks again";
pub const UPDATED_JUST_NOW: &str = "updated just now";
pub const UPDATED_MIN_AGO: &str = "updated {} min ago";
pub const UPDATED_H_AGO: &str = "updated {} h ago";
pub const DRAFT: &str = "Draft";
pub const CHECKS_PASS: &str = "Checks passed";
pub const CHECKS_FAIL: &str = "Checks failing";
pub const CHECKS_PENDING: &str = "Checks running";
pub const CHECKS_NEUTRAL: &str = "Checks skipped";
pub const CHECKS_NONE: &str = "No checks";
pub const REVIEW_APPROVED: &str = "Approved";
pub const REVIEW_CHANGES: &str = "Changes requested";
pub const REVIEW_REQUIRED: &str = "Review required";
pub const OPEN_PR: &str = "Open";
pub const CHECKOUT_PR: &str = "Check out";
pub const OPEN_IN_BROWSER: &str = "Open in browser";
pub const COPY_LINK: &str = "Copy link";
pub const COPY_CLOSES: &str = "Copy \"Closes #n\" for a pull request";
pub const MERGE_PR: &str = "Merge…";
pub const MARK_READY: &str = "Ready for review";
pub const TO_DRAFT: &str = "Convert to draft";
pub const COMMENT: &str = "Comment…";
pub const APPROVE: &str = "Approve…";
pub const REQUEST_CHANGES: &str = "Request changes…";
pub const PR_BY: &str = "by";
pub const PR_INTO: &str = "into";
pub const PR_FROM_FORK: &str = "from a fork";
pub const DESCRIPTION_NONE: &str = "No description.";
pub const REVIEWERS: &str = "Reviewers";
pub const NO_REVIEWERS: &str = "No reviews or requests yet.";
pub const REVIEW_PENDING: &str = "asked";
pub const LABELS: &str = "Labels";
pub const CHECKS: &str = "Checks";
pub const COMMITS: &str = "Commits";
pub const FILES_CHANGED: &str = "Files changed";
pub const PR_FILES_NOT_LOCAL: &str = "The pull request's commits are not on this computer yet. Get them to see each file's changes; no branch is made.";
pub const PR_GET_COMMITS: &str = "Get the commits";
pub const FETCHING_PR: &str = "Getting the pull request's commits";
pub const PR_LOADING: &str = "Loading the pull request…";
pub const START_PR: &str = "Start a pull request…";
pub const START_PR_TITLE: &str = "Start a pull request";
pub const PR_TITLE: &str = "Title";
pub const PR_BODY: &str = "Description";
pub const PR_BASE: &str = "Into branch (base)";
pub const PR_REVIEWERS: &str = "Reviewers (optional, comma-separated)";
pub const PR_LABELS: &str = "Labels (optional, comma-separated)";
pub const PR_ISSUES: &str = "Closes issues (optional, e.g. 12, 15)";
pub const PR_DRAFT: &str = "Open as a draft";
pub const PR_CREATE: &str = "Open pull request";
pub const PR_WILL_PUSH: &str = "The branch is pushed first, because GitHub needs it.";
pub const CREATING_PR: &str = "Opening the pull request";
pub const PR_CREATED: &str = "Pull request opened:";
pub const PR_NEEDS_TITLE: &str = "A pull request needs a title.";
pub const PR_NO_REMOTE: &str = "This repository has no remote to push the branch to.";
pub const MERGE_PR_TITLE: &str = "Merge pull request";
pub const MERGE_METHOD_MERGE: &str = "Create a merge commit";
pub const MERGE_METHOD_SQUASH: &str = "Squash and merge";
pub const MERGE_METHOD_REBASE: &str = "Rebase and merge";
pub const MERGE_DELETE_BRANCH: &str = "Delete the branch afterwards";
pub const MERGE_PR_OK: &str = "Merge on GitHub";
pub const COMMENT_TITLE: &str = "Comment on the pull request";
pub const APPROVE_TITLE: &str = "Approve the pull request";
pub const REQUEST_CHANGES_TITLE: &str = "Request changes";
pub const COMMENT_PLACEHOLDER: &str = "Write a comment (Markdown)";
pub const APPROVE_PLACEHOLDER: &str = "An optional comment";
pub const SEND: &str = "Send";
pub const CHANGES_NEED_TEXT: &str =
    "Say what should change: GitHub needs a comment to request changes.";
pub const CHECKS_BUTTON: &str = "Checks";
pub const VIEW_LOGS: &str = "View logs:";
pub const RERUN_FAILED: &str = "Re-run failed jobs:";
pub const RERUN_STARTED: &str = "Re-run started for";
pub const GH_DONE: &str = "Done on GitHub.";
pub const PR_TAB_CONVERSATION: &str = "Conversation";
pub const PR_WANTS_MERGE: &str = "wants to merge";
pub const STATE_OPEN: &str = "Open";
pub const STATE_CLOSED: &str = "Closed";
pub const STATE_MERGED: &str = "Merged";
pub const REVIEW_MENU: &str = "Review";
pub const MORE_ACTIONS: &str = "More actions";
pub const TIMELINE_NONE: &str = "No comments yet.";
pub const EDITED: &str = "edited";
pub const REVIEW_COMMENTED: &str = "Reviewed";
pub const REVIEW_DISMISSED: &str = "Review dismissed";
pub const ISSUE_LOADING: &str = "Loading the issue…";
pub const ISSUE_CLOSE: &str = "Close issue";
pub const ISSUE_REOPEN: &str = "Reopen issue";
pub const ISSUE_COMMENT_TITLE: &str = "Comment on the issue";
pub const NEW_ISSUE: &str = "New issue…";
pub const NEW_ISSUE_TITLE: &str = "New issue";
pub const NEW_ISSUE_OK: &str = "Open issue";
pub const ISSUE_TITLE_PH: &str = "Title";
pub const ISSUE_BODY_PH: &str = "Description (Markdown, optional)";
pub const ISSUE_NEEDS_TITLE: &str = "An issue needs a title.";
pub const ISSUE_CREATED: &str = "Issue opened:";
pub const ASSIGNEES: &str = "Assignees";
pub const CMD_PR_TAB_CONVERSATION: &str = "Pull request: Conversation";
pub const CMD_PR_TAB_COMMITS: &str = "Pull request: Commits";
pub const CMD_PR_TAB_FILES: &str = "Pull request: Files changed";
pub const CMD_PR_TAB_CHECKS: &str = "Pull request: Checks";

// Search, graph filters, file history, blame, compare, links
pub const SEARCH: &str = "Search";
pub const SHEET_SEARCH: &str = "Find a shortcut";
pub const SHEET_NONE: &str = "No shortcut matches";
pub const SEARCH_PLACEHOLDER: &str = "Search commits (Enter: next match)";
pub const SEARCH_MESSAGE: &str = "Message";
pub const SEARCH_AUTHOR: &str = "Author";
pub const SEARCH_ID: &str = "Commit id";
pub const SEARCH_CHANGES: &str = "Changes containing";
pub const SEARCH_CHANGED_LINES: &str = "Changed lines matching";
pub const SEARCH_PATH: &str = "File or folder";
pub const MATCH_CASE: &str = "Aa";
pub const MATCH_CASE_TIP: &str = "Match case";
pub const REGEX: &str = ".*";
pub const REGEX_TIP: &str = "Regular expression";
pub const SEARCHING: &str = "Searching…";
pub const NO_MATCHES: &str = "No matches";
pub const MATCHES_OF: &str = "of";
pub const CMD_SEARCH_BOX_NEXT: &str = "Next search match, from the search box";
pub const CMD_SEARCH_BOX_PREV: &str = "Previous search match, from the search box";
pub const AREA_GENERAL: &str = "General";
pub const AREA_TABS: &str = "Repositories, tabs and windows";
pub const AREA_VIEW: &str = "View";
pub const AREA_GRAPH: &str = "Graph";
pub const AREA_SEARCH: &str = "Search";
pub const AREA_FILES: &str = "Files";
pub const AREA_DIFF: &str = "Diff";
pub const AREA_COMMIT: &str = "Commit";
pub const AREA_BRANCHES: &str = "Branches and remotes";
pub const AREA_OPERATIONS: &str = "Merge, rewrite (rebase) and bisect";
pub const AREA_GITHUB: &str = "GitHub";
pub const AREA_AI: &str = "AI";
pub const NEXT_MATCH: &str = "Next match (Down, Enter or F3)";
pub const PREV_MATCH: &str = "Previous match (Up, Shift+Enter or Shift+F3)";
pub const CLOSE_SEARCH: &str = "Close search (Escape)";
pub const NOT_IN_GRAPH: &str =
    "That commit is not in the graph as it is filtered now. Show everything to find it.";
pub const NOT_ON_COMPUTER: &str =
    "That commit is not on this computer. Fetch (or Get the commits on a pull request) first.";
pub const FILTER: &str = "Filter";
pub const FILTER_AUTHOR: &str = "Only commits by…";
pub const FILTER_DATES: &str = "Only commits between dates…";
pub const SHOW_EVERYTHING: &str = "Show everything";
pub const FILTER_AUTHOR_TITLE: &str = "Show only commits by";
pub const FILTER_AUTHOR_FIELD: &str = "Name or email (part of it is enough)";
pub const FILTER_DATES_TITLE: &str = "Show only commits between";
pub const FILTER_FROM: &str = "From (YYYY-MM-DD, empty for no start)";
pub const FILTER_TO: &str = "To (YYYY-MM-DD, empty for no end)";
pub const BAD_DAY: &str = "Dates are written as YYYY-MM-DD, for example 2026-12-14.";
pub const FILTER_ONLY: &str = "Only";
pub const FILTER_HIDDEN: &str = "Hidden";
pub const FILTER_BY: &str = "By";
pub const FILTER_FROM_SHORT: &str = "From";
pub const FILTER_TO_SHORT: &str = "To";
pub const FILTER_FLAT: &str = "(shown as a list: lines between commits are left out)";
pub const CLEAR_FILTER: &str = "Clear this filter";
pub const SOLO_BRANCH: &str = "Show only this branch";
pub const SOLO_ADD: &str = "Also show this branch";
pub const HIDE_BRANCH: &str = "Hide this branch";
pub const FILE_HISTORY: &str = "File history";
pub const BLAME: &str = "Blame";
pub const CHECKOUT_FILE_HERE: &str = "Restore this file as it was here";
pub const CHECKOUT_FILE_TITLE: &str = "Overwrite your changes to this file?";
pub const CHECKOUT_FILE_OK: &str = "Overwrite";
pub const CHECKOUT_FILE_BODY: &str = "has changes that are not committed. Taking the version from";
pub const CHECKOUT_FILE_BODY_END: &str = "replaces them, and they cannot be got back.";
pub const COPY_FILE_LINK: &str = "Copy link to file on GitHub";
pub const COPY_LINE_LINK: &str = "Copy link to this line on GitHub";
pub const SHOW_IN_GRAPH: &str = "Show in graph";
pub const HISTORY_OF: &str = "History of";
pub const BLAME_OF: &str = "Blame of";
pub const AT: &str = "at";
pub const WORKING_COPY: &str = "working copy";
pub const IGNORE_WHITESPACE: &str = "Ignore whitespace";
pub const BOUNDARY_TIP: &str = "The oldest commit looked at: the line may be older.";
pub const NO_HISTORY: &str = "No commits on this branch touched this file.";
pub const COMPARE_WITH: &str = "Compare with…";
pub const COMPARE_WITH_CURRENT: &str = "Compare with current branch";
pub const COMPARE_TITLE: &str = "Compare with";
pub const COMPARE_FIELD: &str = "Branch, tag or commit id";
pub const COMPARE: &str = "Compare";
pub const NOT_A_REVISION: &str = "names no commit here.";
pub const SAME_REVISIONS: &str = "Both sides are the same commit: nothing differs.";

// Worktrees, submodules, LFS, bare repositories
pub const WORKTREES: &str = "Worktrees";
pub const SUBMODULES: &str = "Submodules";
pub const WT_CURRENT: &str = "This window";
pub const WT_DETACHED: &str = "not on a branch";
pub const WT_CLEAN: &str = "No changes";
pub const WT_CHANGES: &str = "files changed";
pub const WT_LOCKED: &str = "Locked";
pub const WT_PRUNABLE: &str = "Folder is gone: Prune removes it from the list";
pub const WT_SWITCH: &str = "Open here";
pub const WT_NEW_TAB: &str = "Open in new tab";
pub const WT_OPEN_HERE: &str = "Open here";
pub const WT_CREATED_TITLE: &str = "Worktree created. Open it?";
pub const WT_NOT_NOW: &str = "Not now";
pub const WT_OPEN_ITS: &str = "Open its worktree";
pub const WT_OPEN_ITS_TAB: &str = "Open its worktree in new tab";
pub const WT_OPEN_ITS_WINDOW: &str = "Open its worktree in new window";
pub const WT_NEW_WINDOW: &str = "Open in new window";
pub const WT_OPEN_FOLDER: &str = "Show in folder";
pub const WT_COPY_PATH: &str = "Copy path";
pub const WT_LOCK: &str = "Lock…";
pub const WT_UNLOCK: &str = "Unlock";
pub const WT_REMOVE: &str = "Remove worktree…";
pub const WT_PRUNE: &str = "Prune missing worktrees";
pub const WT_LOCK_TITLE: &str = "Lock worktree";
pub const WT_LOCK_REASON: &str = "Reason (optional), e.g. on a USB drive";
pub const WT_LOCK_OK: &str = "Lock";
pub const WT_REMOVE_TITLE: &str = "Remove this worktree?";
pub const WT_REMOVE_BODY: &str = "Its folder is deleted. The branch stays, with all its commits:";
pub const WT_REMOVE_OK: &str = "Remove";
pub const WT_FORCE_TITLE: &str = "This worktree has changes";
pub const WT_FORCE_BODY: &str = "has changes that are not committed. Removing it anyway throws them away, and they cannot be got back.";
pub const WT_FORCE_OK: &str = "Remove and lose changes";
pub const WT_CREATE: &str = "Create worktree from here…";
pub const WT_CREATE_PICK: &str = "Choose the folder that will hold the new worktree";
pub const WT_CREATE_TITLE: &str = "Create worktree";
pub const WT_CREATE_FOLDER: &str = "New folder name";
pub const WT_CREATE_BRANCH: &str = "New branch name (leave empty to use the existing branch)";
pub const WT_CREATE_NEW_BRANCH: &str = "New branch name";
pub const WT_CREATE_OK: &str = "Create and open";
pub const WT_NEEDS_BRANCH: &str =
    "That branch is already open in another worktree: give a new branch name for this one.";
pub const WT_HELD_TITLE: &str = "This branch is open in another worktree";
pub const WT_ELSEWHERE: &str = "Open in another worktree:";
pub const SUB_UP_TO_DATE: &str = "Up to date";
pub const SUB_NOT_INIT: &str = "Not set up: Update downloads it";
pub const SUB_OUT_OF_DATE: &str = "At another commit than this repo records";
pub const SUB_CONFLICT: &str = "In conflict";
pub const SUB_DIRTY: &str = "has changes inside";
pub const SUB_OPEN: &str = "Open as its own repository";
pub const SUB_UPDATE: &str = "Update (go to the commit this repository expects)";
pub const SUB_UPDATE_ALL: &str = "Update all submodules";
pub const SUB_UPDATING: &str = "Updating submodules";
pub const SUB_CHANGE: &str = "Submodule moved";
pub const SUB_HEADING: &str = "Submodule";
pub const SUB_ADDED: &str = "Submodule added at";
pub const SUB_REMOVED: &str = "Submodule removed; it was at";
pub const SUB_UNAVAILABLE: &str =
    "The commits are not available here: update or fetch the submodule to see them.";
pub const SUB_BACKWARDS: &str = "taken away";
pub const SUB_NO_COMMITS: &str = "No commits between the two.";
pub const LFS_BADGE: &str = "LFS";
pub const LFS_BADGE_TIP: &str = "Stored with Git LFS";
pub const LFS_MISSING: &str = "This repository stores some files with Git LFS, but git-lfs is not installed, so those files show as small pointer files. Install it from https://git-lfs.com, then press Refresh.";
pub const LFS_NOT_SET_UP: &str = "This repository uses Git LFS, but LFS is not set up for it yet, so large files will not download.";
pub const LFS_SET_UP: &str = "Set up LFS for this repository";
pub const LFS_TRACK_FILE: &str = "Track this file with LFS";
pub const LFS_TRACK_EXT: &str = "Track all files of this type with LFS";
pub const LFS_UNTRACK: &str = "Stop tracking with LFS";
pub const LFS_LOCK: &str = "Lock file (LFS)";
pub const LFS_UNLOCK: &str = "Unlock file (LFS)";
pub const LFS_FORCE_UNLOCK: &str = "Break someone else's lock…";
pub const LFS_FORCE_UNLOCK_TITLE: &str = "Break this lock?";
pub const LFS_FORCE_UNLOCK_BODY: &str = "is locked by someone else. Breaking the lock lets anyone change it, and their work may clash with yours:";
pub const LFS_LOCKED_BY: &str = "Locked by";
pub const LFS_LOCKED_BY_YOU: &str = "Locked by you";
pub const LFS_PUSH_LOCKED: &str = "The push was stopped because it changes files someone else has locked with Git LFS. Ask them to unlock the files (or, if you must, break the lock from Repository settings), then push again.";
pub const LFS_POINTER: &str = "Git LFS file";
pub const LFS_SIZE_OLD: &str = "Before";
pub const LFS_SIZE_NEW: &str = "After";
pub const LFS_NOT_DOWNLOADED: &str = "The file's content is not downloaded here.";
pub const LFS_DOWNLOADING: &str = "Downloading LFS files";
pub const RS_LFS: &str = "Git LFS";
pub const RS_LFS_VERSION: &str = "git-lfs";
pub const RS_LFS_PRUNE: &str = "Prune old LFS files";
pub const RS_LFS_PRUNE_TITLE: &str = "Prune old LFS files?";
pub const RS_LFS_PRUNE_BODY: &str = "Deletes local copies of LFS files that are already pushed and not needed by recent commits. They download again when needed.";
pub const RS_LOCKS: &str = "Locks";
pub const RS_LOCKS_LOAD: &str = "Read locks";
pub const RS_LOCKS_NONE: &str = "No files are locked.";
pub const RS_LOCKS_ERROR: &str = "Could not read locks (the LFS server may not support them):";
pub const RS_BARE: &str = "Bare repository";
pub const RS_OBJECT_FORMAT: &str = "Object format";
pub const RS_FORMAT_UNTESTED: &str =
    "not tested with Git-eze: anything that does not depend on id length works";
pub const BARE_BANNER: &str = "This is a bare repository: it has no working files, so staging, committing, switching, pull and setting changes aside are off. Branches, tags, history and push still work.";
pub const BARE_NO_WORK_TREE: &str = "Needs working files: this repository is bare.";

// Tabs, windows, palette, keyboard, settings, diff tools
pub const NEW_TAB: &str = "New tab";
pub const PIN: &str = "Pin";
/// Takes a folder off the Recent list.
pub const RECENT_FORGET: &str = "Remove from recent";
pub const UNPIN: &str = "Unpin";
pub const OPEN_HERE: &str = "Open here";
pub const OPEN_NEW_TAB: &str = "Open in new tab";
pub const OPEN_NEW_WINDOW: &str = "Open in new window";
pub const TAB_CLOSE_OTHERS: &str = "Close other tabs";
pub const TAB_MOVE_NEW_WINDOW: &str = "Move tab to new window";
pub const TAB_MOVE_TO: &str = "Move tab to window:";
pub const CMD_PALETTE: &str = "Command palette";
pub const CMD_SHORTCUTS: &str = "Keyboard shortcuts";
pub const CMD_SWITCH_REPO: &str = "Switch repository…";
pub const CMD_NEW_TAB: &str = "New tab";
pub const CMD_CLOSE_TAB: &str = "Close tab";
pub const CMD_NEXT_TAB: &str = "Next tab";
pub const CMD_PREV_TAB: &str = "Previous tab";
pub const CMD_NEW_WINDOW: &str = "New window";
pub const CMD_TOGGLE_LOG: &str = "Show or hide the command log";
pub const CMD_SETTINGS: &str = "Settings";
pub const CMD_SETTINGS_SEARCH: &str = "Search settings";
pub const CMD_SETTINGS_NEXT: &str = "Next settings group";
pub const CMD_SETTINGS_PREV: &str = "Previous settings group";
pub const SETTINGS_SHORT: &str = "Settings";
pub const CMD_TOGGLE_THEME: &str = "Switch theme (dark, light, follow the system)";
pub const CMD_ZOOM_IN: &str = "Make everything larger";
pub const CMD_ZOOM_OUT: &str = "Make everything smaller";
pub const CMD_ZOOM_RESET: &str = "Reset the size";
pub const CMD_FOCUS_GRAPH: &str = "Go to the graph";
pub const CMD_FOCUS_FILES: &str = "Go to the file list";
pub const CMD_FOCUS_DIFF: &str = "Go to the diff";
pub const CMD_BACK: &str = "Back to the previous commit";
pub const CMD_FORWARD: &str = "Forward to the next commit";
pub const CMD_NEXT_COMMIT: &str = "Next commit (in the graph)";
pub const CMD_PREV_COMMIT: &str = "Previous commit (in the graph)";
pub const CMD_GROW_PICK_NEXT: &str = "Pick the next commit too (in the graph)";
pub const CMD_GROW_PICK_PREV: &str = "Pick the previous commit too (in the graph)";
pub const CMD_CLEAR_PICKS: &str = "Clear the picked commits (in the graph)";
pub const CMD_NEXT_FILE: &str = "Next file (in the file list)";
pub const CMD_PREV_FILE: &str = "Previous file (in the file list)";
pub const CMD_OPEN_FILE: &str = "Show the file's diff";
pub const CMD_CLOSE_DIFF: &str = "Close the diff";
pub const CMD_FIND_IN_DIFF: &str = "Find in the diff";
pub const CMD_NEXT_HUNK: &str = "Next change in the diff";
pub const CMD_PREV_HUNK: &str = "Previous change in the diff";
pub const CMD_IGNORE_WHITESPACE: &str = "Ignore whitespace in diffs";
pub const CMD_COPY_DIFF_LINES: &str = "Copy selected diff lines";
pub const CMD_WORD_HIGHLIGHT: &str = "Highlight changed words, letters or whole lines";
pub const CMD_SEARCH: &str = "Search commits";
pub const CMD_SEARCH_NEXT: &str = "Next search match";
pub const CMD_SEARCH_PREV: &str = "Previous search match";
pub const CMD_CLOSE_SEARCH: &str = "Close search";
pub const CMD_STOP_AUTOSCROLL: &str = "Stop scrolling";
pub const CMD_COMMIT: &str = "Commit staged changes";
pub const CMD_STAGE_AND_COMMIT: &str = "Stage everything and commit";
pub const CMD_FETCH: &str = "Fetch";
pub const CMD_PULL: &str = "Pull";
pub const CMD_PUSH: &str = "Push";
pub const CMD_NEW_BRANCH: &str = "New branch…";
pub const CMD_ADD_REMOTE: &str = "Add remote…";
pub const CMD_OPEN_RESOLVER: &str = "Resolve the next conflict";
pub const CMD_CONTINUE_OP: &str = "Continue the paused operation";
pub const CMD_ABORT_OP: &str = "Abort the paused operation";
pub const CMD_STAGE_LINES: &str = "Stage or unstage the selected lines";
pub const CMD_SELECT_LINE_DOWN: &str = "Select the next changed line";
pub const CMD_SELECT_LINE_UP: &str = "Select the previous changed line";
/// Before a next-step suggestion at the top of the command palette (N2e).
pub const SUGGESTED: &str = "Suggested:";
pub const SWITCH_PLACEHOLDER: &str = "Type a repository name…";
pub const FIND_IN_DIFF: &str = "Find in this diff";
pub const FIND_NEXT: &str = "Next match (Enter)";
pub const FIND_PREV: &str = "Previous match (Shift+Enter)";
pub const DIFF_WHOLE_FILE: &str = "Whole file";
// The diff header's tooltips (N2j): each icon button is named by one.
pub const DIFF_UNIFIED_TIP: &str = "Unified: old and new lines in one column";
pub const DIFF_SPLIT_TIP: &str = "Split: old lines on the left, new on the right";
pub const HIGHLIGHT_WORDS_TIP: &str = "Highlight changed words";
pub const HIGHLIGHT_LETTERS_TIP: &str = "Highlight changed letters";
pub const HIGHLIGHT_LINES_TIP: &str = "Highlight whole lines only";
pub const IGNORE_WHITESPACE_NAMED_TIP: &str =
    "Ignore whitespace: hide changes that only add, remove or move spaces";
pub const DIFF_WHOLE_FILE_TIP: &str = "Show the whole file";
pub const DIFF_CHANGES_ONLY_TIP: &str = "Show only the changes";
pub const DIFF_CLOSE_TIP: &str = "Close the diff";
pub const IMAGE_BEFORE: &str = "Before";
pub const IMAGE_AFTER: &str = "After";
// File previews (plan `file-preview`): what a binary file is, shown in place of "no changes".
pub const FP_NONE: &str = "Not in this version.";
pub const FP_TOO_LARGE: &str = "Too large to preview";
pub const FP_PREVIEW_ANYWAY: &str = "Preview anyway";
pub const FP_PREVIEW_ANYWAY_TIP: &str =
    "Read the whole file and show it. Large files take memory and time.";
pub const FP_LFS: &str = "Stored in Git LFS";
pub const FP_LFS_OBJECT: &str = "object";
pub const FP_SIDE_BY_SIDE: &str = "Side by side";
pub const FP_SWIPE: &str = "Swipe";
pub const FP_ONION: &str = "Onion skin";
pub const FP_ARCHIVE_SAME: &str = "The same files, with the same sizes.";
pub const DIFF_RENDERED_TIP: &str = "Show it rendered";
pub const DIFF_SHOW_CHANGES_TIP: &str = "Show the changes";
pub const CMD_RENDERED: &str = "Show rendered or changes";
pub const FP_RENDER_INVALID: &str = "This file can't be rendered: it isn't valid for its kind.";
pub const FP_TABLE_CUT: &str = "Only the first rows and columns are shown.";
pub const FP_OPEN_PLAYER: &str = "Open in player";
pub const FP_OPEN_PLAYER_TIP: &str = "Play it in your computer's default video player. A stored version is copied to the app's cache folder first.";
pub const FP_PLAY: &str = "Play";
pub const FP_PLAY_TIP: &str =
    "Play it here, with sound, through your computer's own video support.";
pub const FP_PAUSE: &str = "Pause";
pub const FP_MUTE: &str = "Mute";
pub const FP_UNMUTE: &str = "Unmute";
pub const FP_BACK_5: &str = "Back 5 seconds";
pub const FP_FORWARD_5: &str = "Forward 5 seconds";
pub const FP_SEEK_TIP: &str = "Click to jump to that point";
pub const FP_CLOSE_VIDEO: &str = "Stop and close the video";
pub const FP_VIDEO_STARTING: &str = "Starting…";
pub const FP_READ_FAILED: &str = "Can't read this version";
pub const WHOLE_WORD: &str = "W";
pub const WHOLE_WORD_TIP: &str = "Whole words only";
pub const WALK_FIRST_PARENT: &str = "First parent only";
pub const WALK_MERGES_ONLY: &str = "Merge commits only";
pub const BROWSE_FILES: &str = "Browse files at this commit";
pub const BROWSE_AT: &str = "Files at";
pub const NO_FILES: &str = "No files.";
pub const SET_PROGRAMS: &str = "Programs";
pub const SET_FORGE_HOSTS: &str = "Provider per host";
pub const SETH_FORGE_HOSTS: &str =
    "For a self-hosted server: host=github, or host=plain for git only. github.com needs no entry";
pub const SET_FORGE_HOSTS_HINT: &str = "git.example.com=github";
pub const SETK_FORGES: &str = "provider forge host server github gitlab self-hosted remote plain";
pub const SET_REPO_FORGES: &str = "Provider per remote";
pub const FORGE_GITHUB: &str = "GitHub";
pub const FORGE_GITLAB: &str = "GitLab";
pub const FORGE_AZURE: &str = "Azure DevOps";
pub const FORGE_GITEA: &str = "Gitea / Forgejo";
pub const FORGE_PLAIN: &str = "Plain git";
pub const FORGE_NO_REMOTES: &str = "No remotes: plain git";
pub const SET_GIT: &str = "git program";
pub const SET_GH: &str = "gh program";
pub const SET_GIT_HINT: &str = "The git found on this computer";
pub const SET_GH_HINT: &str = "The gh found on this computer";
pub const SET_GLAB: &str = "glab program";
pub const SET_GLAB_HINT: &str = "The glab found on this computer";
pub const SET_AZ: &str = "az program";
pub const SET_AZ_HINT: &str = "The az found on this computer";
pub const SET_TEA: &str = "tea program";
pub const SET_TEA_HINT: &str = "The tea found on this computer";
pub const SET_THEME: &str = "Theme";
pub const THEME_DARK: &str = "Dark";
pub const THEME_LIGHT: &str = "Light";
pub const THEME_MIDNIGHT: &str = "Midnight";
pub const THEME_PAPER: &str = "Paper";
pub const THEME_SYSTEM: &str = "Follow the system";
pub const SET_UI_FONT: &str = "Interface font";
pub const SET_MONO_FONT: &str = "Code font";
pub const SET_FONT_HINT: &str = "The theme's own";
pub const SET_SCALE: &str = "Size";
pub const SET_RESET: &str = "Reset";
pub const SET_AVATARS: &str = "Author pictures";
pub const SET_PULL: &str = "Pull";
pub const SET_FETCH: &str = "Fetch in the background";
pub const SET_PR_BASE: &str = "Default base for pull requests";
pub const SET_PR_BASE_HINT: &str = "The repository's default branch";
pub const SET_PRIVATE_REFS: &str = "Show other tools' hidden markers";
pub const SET_RESTORE: &str = "Reopen windows and tabs at start";

// Settings: groups, hints and search

pub const SETG_GENERAL: &str = "General";
pub const SETG_APPEARANCE: &str = "Appearance";
pub const SETG_ACCOUNTS: &str = "Accounts";
pub const SETG_REPOSITORY: &str = "Repository";
pub const SETG_ADVANCED: &str = "Advanced";
pub const SETG_ABOUT: &str = "About";
pub const SET_ABOUT: &str = "Git-eze";
pub const SETH_ABOUT: &str = "Free and open source, under the MIT licence.";
pub const SETK_ABOUT: &str = "about version licence license mit copyright";
pub const SET_LICENCES: &str = "Open-source licences";
pub const SETH_LICENCES: &str = "Every component built into Git-eze, and its licence.";
pub const SETK_LICENCES: &str = "licence license third party notices copyright open source credits";
pub const SET_SHOW: &str = "Show";
pub const LICENCES_SEARCH: &str = "Find a component or licence";
pub const SET_SEARCH: &str = "Search settings";
pub const SET_NO_MATCH: &str = "No setting matches.";
pub const SET_NO_REPO: &str = "Open a repository to change its settings.";
pub const SET_MORE: &str = "More options";
pub const SET_DETAILS: &str = "Details";
pub const SET_CHANGE: &str = "Change…";
pub const SET_SIGN_IN: &str = "Sign in";
pub const SET_FETCH_NEVER: &str = "Never";
pub const SET_FETCH_EVERY: &str = "Every";
pub const SET_FETCH_MINUTES: &str = "minutes";
pub const SET_JOSH: &str = "Folder as its own repo";
pub const SET_INSTALLED: &str = "Installed";
pub const SET_DOWNLOAD_LFS: &str = "Download files";
pub const SET_LFS_FILES: &str = "files";
pub const SET_DANGER: &str = "Undo or clear";
pub const SET_FOLDER: &str = "Folder";
pub const SETH_PULL: &str = "How Pull brings in new commits";
pub const SETH_FETCH: &str = "Looks for new commits on your remotes";
pub const SETH_AVATARS: &str = "From GitHub or Gravatar";
pub const SETH_AUTO_CG: &str = "Builds a lookup file when history loads slowly";
pub const SETH_PRIVATE_REFS: &str = "They can fill the graph with unrelated commits";
pub const SETH_TERMINALS_FOLLOW: &str = "Changing tabs switches your terminals' GitHub account too";
pub const SETH_JOSH: &str = "Opens one folder's history as a separate repo";
pub const SETH_PROGRAMS: &str = "Uses git and the providers' programs from this computer";
pub const SETH_PROGRAMS_CUSTOM: &str = "Uses programs you chose";
pub const SETK_PULL: &str = "merge rebase fast-forward upstream";
pub const SETK_FETCH: &str = "remote interval minutes automatic refresh";
pub const SETK_PR_BASE: &str = "pull request branch github target";
pub const SETK_RESTORE: &str = "session windows tabs startup reopen";
pub const SETK_THEME: &str = "dark light midnight paper system colour color mode";
pub const SETK_SCALE: &str = "zoom scale bigger smaller text";
pub const SETK_FONT: &str = "typeface text";
pub const SETK_AVATARS: &str = "gravatar faces images privacy avatars";
pub const SETK_ACCOUNTS: &str = "github sign in sign out login user";
pub const SETK_IDENTITY: &str = "author email user name identity commit";
pub const SETK_SIGNIN: &str = "github account login sign in user";
pub const SETK_LFS: &str = "large files storage download";
pub const SETK_REPO_MORE: &str =
    "lfs locks prune josh folder views saved login credential worktrees danger clear";
pub const SETK_UPDATES: &str = "version upgrade new release";
pub const SETK_AUTO_CG: &str = "commit-graph performance speed slow large";
pub const SETK_PRIVATE_REFS: &str = "refs hidden graph tools";
pub const SETK_TERMINALS: &str = "terminal gh account switch shell";
pub const SETK_JOSH: &str = "josh folder subfolder filter split monorepo";
pub const SETK_PROGRAMS: &str =
    "git gh glab gitlab az azure tea gitea forgejo program path executable";

// Plain-words tooltips for the five toolbar words git users search for (decisions/plain-words.md D1).
pub const FETCH_TIP: &str = "Fetch: see what's new on the server, without changing your files";
pub const PUSH_TIP: &str = "Push: send your commits to the server";
pub const STASH_TIP: &str = "Stash: set your changes aside to work on something else";
pub const POP_TIP: &str = "Pop: bring back the changes you last set aside";
/// The detached-commit dialog names the commit by its message.
pub const DETACH_AT: &str = "Commit:";
pub const DETACH_OK: &str = "Go there";

// The paused operation's box, in the commit box's place (plan `switching-and-conflicts`).
pub const OP_BOX_MERGE: &str = "Merging";
pub const OP_BOX_REBASE: &str = "Putting your commits on top (rebasing)";
pub const OP_BOX_CHERRY_PICK: &str = "Copying a commit here";
pub const OP_BOX_REVERT: &str = "Undoing a commit";
pub const OP_BOX_AM: &str = "Applying patches";
pub const OP_BOX_RESOLVE_FIRST: &str = "Resolve the files in conflict above, then continue.";
pub const OP_BOX_READY: &str = "Nothing left in conflict. Continue when you are ready.";

#[cfg(test)]
mod count_tests {
    use super::*;

    #[test]
    fn delete_warnings_count_one_commit_in_the_singular() {
        assert!(del_lost(1).starts_with("1 commit is only"));
        assert!(del_lost(3).starts_with("3 commits are only"));
        assert!(force_delete_desc(1).contains("1 commit that is"));
        assert!(force_delete_desc(1).ends_with("lose that commit."));
        assert!(force_delete_desc(2).contains("2 commits that are"));
    }
}
