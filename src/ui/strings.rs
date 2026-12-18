//! Every word the UI shows, in one place so translation can be added later. English only in v1.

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
pub const DETACHED: &str = "detached HEAD";
pub const LOADING: &str = "Loading…";
pub const OPENING_REPO: &str = "Opening the repository…";
pub const LOADING_MORE: &str = "Loading more commits…";
pub const NO_COMMITS: &str = "No commits yet.";
pub const COMMIT: &str = "Commit";
pub const PARENTS: &str = "Parents";
pub const EOL_ONLY_TO_LF: &str = "Only the line endings changed: Windows endings (CRLF) became Unix ones (LF). The text is the same.";
pub const EOL_ONLY_TO_CRLF: &str = "Only the line endings changed: Unix endings (LF) became Windows ones (CRLF). The text is the same.";
pub const EOL_ONLY_MIXED: &str =
    "Only the line endings changed, between Windows (CRLF) and Unix (LF). The text is the same.";
pub const COPY_SHA: &str = "Copy commit id";
/// The detail pane's copy button: its copy icon says what a click does.
pub const COMMIT_ID_BUTTON: &str = "Commit id";
pub const CONFLICTED: &str = "Conflicted";
pub const SPEEDING_UP: &str = "Speeding up history for this repository…";
pub const SPED_UP: &str = "History will now load faster";
pub const SET_AUTO_COMMIT_GRAPH: &str = "Speed up large repositories automatically";
pub const SLOW_GRAPH: &str = "History loads slowly in this repository. Speeding it up saves a small index inside the repository; nothing else changes.";
pub const SPEED_UP: &str = "Speed up";
pub const SPEED_UP_TIP: &str = "Runs git commit-graph write --reachable (shown in the command log)";
pub const COPY_SHORT_SHA: &str = "Copy short commit id";
pub const COPY_SUBJECT: &str = "Copy commit message";
pub const CHANGED_FILES: &str = "Changed files";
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
pub const REBASE_SUBMENU: &str = "Rebase";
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
pub const DISCARD_FILE: &str = "The changes to this file will be lost. This cannot be undone.";
pub const DISCARD_HUNK_TITLE: &str = "Discard these lines?";
pub const DISCARD_HUNK: &str =
    "The selected changes will be removed from the file. This cannot be undone.";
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
pub const COMMIT_BTN: &str = "Commit";
pub const AMEND_BTN: &str = "Amend commit";
pub const STASH_FILE: &str = "Stash file";
pub const OPEN_DIFF_TOOL: &str = "Open in external diff tool";
pub const CREATE_FILE_PATCH: &str = "Create patch from file changes";
pub const DELETE_FILE_TITLE: &str = "Delete this file?";
pub const DELETE_FILE_BODY: &str =
    "It is removed from the folder. A file git has never seen cannot be brought back.";
pub const COMMIT_AND_PUSH: &str = "Commit and push";
pub const COMMIT_MESSAGE: &str = "Commit message";
pub const BOX_COMMIT: &str = "Commit";
pub const BOX_STASH: &str = "Stash";
pub const STASH_CHANGES: &str = "Stash changes";
pub const NEED_SUMMARY: &str = "Write a summary first.";
pub const NOTHING_STAGED: &str =
    "Nothing is staged. Stage some changes, or use Stage all and commit.";
pub const WIP: &str = "// WIP";
/// Above a commit's details while the working tree has changes: "1 file change in working directory".
pub const WD_CHANGES_ONE: &str = "file change in working directory";
pub const WD_CHANGES_MANY: &str = "file changes in working directory";
pub const WD_VIEW: &str = "View change";
pub const CONFLICT_TITLE: &str = "Stage a file with conflict markers?";
pub const CONFLICT_DESC: &str =
    "These files still contain conflict markers (<<<<<<<, =======, >>>>>>>):";
pub const STAGE_ANYWAY: &str = "Stage anyway";
pub const WORKING: &str = "Working…";
pub const LOCAL: &str = "Local";
pub const REMOTE: &str = "Remote";
pub const GONE: &str = "gone";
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
pub const REMOTE_CHECKOUT_KEEP_A: &str = "Check out";
pub const REMOTE_CHECKOUT_KEEP_B: &str = "as it is";
pub const REMOTE_CHECKOUT_RESET_A: &str = "Reset";
pub const REMOTE_CHECKOUT_RESET_B: &str = "to";
pub const REMOTE_CHECKOUT_DIRTY: &str =
    "You have uncommitted changes. Commit or stash them before switching branches.";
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
pub const PULL_FF: &str = "Fast-forward if possible";
pub const PULL_FF_ONLY: &str = "Fast-forward only";
pub const PULL_REBASE: &str = "Rebase";
pub const PULL_DIVERGED: &str = "Pull stopped: your branch and its upstream have both moved on, so it cannot fast-forward. Pull with Rebase or Fast-forward if possible from the Pull menu instead.";
pub const FORCE_PUSH_MENU: &str = "Force push (with lease)…";
pub const FORCE_PUSH_TITLE: &str = "Force push?";
pub const FORCE_PUSH_DESC: &str = "This replaces the branch on the remote with yours. It is refused if someone else pushed since you last fetched, or if you fetched their commits but never took them into your branch.";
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
pub const CHECKOUT: &str = "Checkout";
pub const CHECKOUT_TRACKING: &str = "Checkout (create tracking branch)";
pub const CHECKOUT_DETACHED: &str = "Checkout this commit (detached)";
pub const DETACH_TITLE: &str = "Check out a commit?";
pub const DETACH_DESC: &str = "HEAD will be detached at this commit; new commits will not be on any branch until you create one. Commit:";
pub const CREATE_BRANCH_HERE: &str = "Create branch here…";
pub const CREATE_TAG_HERE: &str = "Create tag here…";
pub const CREATE_ANNOTATED_TAG_HERE: &str = "Create annotated tag here…";
pub const CREATE_BRANCH_TITLE: &str = "Create branch";
pub const CREATE_BRANCH: &str = "Create and check out";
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
    "It is checked out here, so only the copy on the remote can be deleted.";
pub const DEL_CHECKED_OUT: &str =
    "is the branch checked out here. Switch to another branch first, then delete it.";
pub const DEL_REMOTE_NOTE: &str = "The remote copy is deleted for everyone who uses it.";
pub const DEL_NOTHING_LOST: &str = "Every commit on it is also on another branch: nothing is lost.";
pub const DEL_AND_MORE: &str = "and more:";
pub const DELETING_BRANCH: &str = "Deleting branch…";
/// After a worktree is removed: its branch can go too.
pub const WT_DELETE_BRANCH_TOO: &str = "Delete its branch too…";
pub const WT_REMOVED: &str = "Worktree removed. Its branch stays:";
pub const SET_UPSTREAM_MENU: &str = "Set upstream…";
pub const SET_UPSTREAM_TITLE: &str = "Set upstream";
pub const SET_UPSTREAM: &str = "Set upstream";
pub const UPSTREAM_NAME: &str = "Remote branch (e.g. origin/main)";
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
pub const LOCAL_ONLY: &str = "local only: not on the remote";
pub const NOT_PUSHED: &str = "not pushed";

// History operations, undo and redo, stashes, patches, hooks
pub const RESET_MENU: &str = "Reset current branch to here";
pub const RESET_SOFT: &str = "Soft: keep all changes, staged";
pub const RESET_MIXED: &str = "Mixed: keep all changes, unstaged";
pub const RESET_HARD: &str = "Hard: discard all changes…";
pub const RESET_HARD_TITLE: &str = "Hard reset?";
pub const RESET_HARD_OK: &str = "Reset and discard";
pub const REVERT_MENU: &str = "Revert commit";
pub const CHERRY_PICK_MENU: &str = "Cherry-pick commit";
pub const EDIT_MESSAGE_MENU: &str = "Edit commit message…";
pub const EDIT_MESSAGE_TITLE: &str = "Edit commit message";
pub const EDIT_PUSHED_TITLE: &str = "Edit a pushed commit?";
pub const EDIT_PUSHED_DESC: &str = "This commit is already on a remote. Changing its message rewrites it, so the branch will need a force push (with lease) afterwards.";
pub const EDIT_ANYWAY: &str = "Edit anyway";
pub const SAVE: &str = "Save";
pub const DROP_MENU: &str = "Drop commit…";
pub const DROP_TITLE: &str = "Drop this commit?";
pub const DROP_DESC: &str = "Its changes are removed from the branch and the commits after it are replayed on top of its parent. Uncommitted work is set aside and put back. Commit:";
pub const DROP_PUSHED: &str =
    "It is already on a remote, so the branch will need a force push (with lease) afterwards.";
pub const DROP_OK: &str = "Drop commit";
pub const DROP_NOT_ON_BRANCH: &str =
    "Only a commit on the current branch can be dropped. Check out its branch first.";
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
pub const SHOW_COMMIT_CHANGES: &str = "Show this commit's changes";
pub const NO_DIFFERENCES: &str = "No differences: the working directory matches this commit.";
pub const VS_WORKTREE: &str = "vs working directory";
pub const COPY_COMMIT_LINK: &str = "Copy link to commit on GitHub";
pub const COPY_BRANCH_LINK: &str = "Copy link to branch on GitHub";
pub const MERGE_INTO_CURRENT: &str = "Merge into current branch";
pub const REBASE_CURRENT_ONTO: &str = "Rebase current branch onto this";
pub const MERGING: &str = "Merging…";
pub const REBASING: &str = "Rebasing…";
pub const STOPPED_FOR_CONFLICTS: &str = "Stopped for conflicts. Press Resolve to go through each file in conflict, then press Continue; or press Abort to go back to where you were.";
pub const IN_PROGRESS_MERGE: &str = "A merge is in progress.";
pub const IN_PROGRESS_CHERRY_PICK: &str = "A cherry-pick is in progress.";
pub const IN_PROGRESS_REVERT: &str = "A revert is in progress.";
pub const IN_PROGRESS_REBASE: &str = "A rebase is in progress.";
pub const IN_PROGRESS_REBASE_STOPPED: &str = "The rebase stopped here so you can change this commit (amend it, or add commits), then press Continue.";
pub const REBASING_BRANCH: &str = "Rebasing";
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
pub const UNDO_INITIAL: &str = "Nothing to undo: this is the first commit";
pub const UNDO_UNKNOWN: &str = "Cannot undo this kind of action here:";
pub const UNDO_PUSHED: &str =
    "Cannot undo: it is already pushed. Undo never takes back a push; revert the commit instead.";
pub const STASH: &str = "Stash";
pub const POP: &str = "Pop";
pub const STASHES: &str = "Stashes";
pub const STASH_ALL: &str = "Stash all changes (with new files)";
pub const STASH_TRACKED: &str = "Stash tracked changes only";
pub const STASH_WITH_MESSAGE: &str = "Stash with message…";
pub const STASH_TITLE: &str = "Stash changes";
pub const STASH_MESSAGE: &str = "Message (optional)";
pub const NOTHING_TO_STASH: &str = "There are no changes to stash.";
pub const STASH_APPLY: &str = "Apply stash";
pub const STASH_POP: &str = "Pop stash";
pub const STASH_DROP: &str = "Delete stash…";
pub const STASH_DROP_TITLE: &str = "Delete stash?";
pub const STASH_DROP_DESC: &str = "Its changes are thrown away. Stash:";
pub const STASH_VIEW: &str = "Show stash changes";
pub const STASH_CONFLICT: &str = "The stash was applied with conflicts and kept. Press Resolve to go through each file in conflict, then delete the stash when done.";
pub const COPY_STASH_NAME: &str = "Copy stash name";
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
pub const REBASE_FROM_HERE: &str = "Interactive rebase from here…";
pub const REBASE_ONTO_INTERACTIVE: &str = "Rebase current branch onto this interactively…";
pub const MOVE_UP_MENU: &str = "Move commit up";
pub const MOVE_DOWN_MENU: &str = "Move commit down";
pub const CHERRY_PICK_N: &str = "Cherry-pick selected commits";
pub const SQUASH_N: &str = "Squash selected commits into one…";
pub const SQUASH_TITLE: &str = "Squash commits";
pub const SQUASH_OK: &str = "Squash";
pub const SQUASH_NOT_NEXT: &str = "Only commits next to each other on the current branch can be squashed. Select a run of commits without gaps, or use Interactive rebase from here.";
pub const REBASE_TITLE: &str = "Interactive rebase";
pub const REBASE_ONTO: &str = "onto";
pub const REBASE_HELP: &str =
    "Newest at the top. Drag a row, or Alt+Up / Alt+Down, to move it; P R E S F D set the action.";
pub const REBASE_START: &str = "Start rebase";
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
    "That commit is not on the current branch. Check out its branch first.";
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
pub const REBASE_MERGES: &str = "There are merge commits in this range, which an interactive rebase would flatten. Pick a later starting commit, or use merge instead.";
pub const REBASE_NOTHING: &str = "There are no commits to rebase after this one.";
pub const REBASE_PUSHED: &str = "Some of these commits are already on a remote. Rewriting them means the branch will need a force push (with lease) afterwards.";
pub const REBASE_DIRTY: &str =
    "You have uncommitted changes. They will be stashed before the rebase and put back after it.";
pub const REBASE_CONFIRM_TITLE: &str = "Rewrite these commits?";
pub const REBASE_CONFIRM_OK: &str = "Rewrite";
pub const REBASE_IN_PROGRESS: &str =
    "A merge, rebase or cherry-pick is already in progress. Finish or abort it first.";

// Conflicts
pub const NEED_YOU_ONE: &str = "1 file needs you.";
pub const NEED_YOU_MANY: &str = "files need you.";
pub const ALL_RESOLVED: &str =
    "Every conflict is resolved. Press Continue to finish, or Abort to go back.";
pub const STASH_CONFLICTS: &str = "The stash was applied with conflicts.";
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
pub const REBASE_OURS: &str = "the branch you are rebasing onto";
pub const REBASE_THEIRS: &str = "your commit";
pub const STASH_THEIRS: &str = "stashed changes";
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
pub const AREA_OPERATIONS: &str = "Merge, rebase and bisect";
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
pub const CHECKOUT_FILE_HERE: &str = "Checkout file from here";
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
pub const COMPARE_MARKED: &str = "Compare the two selected commits";
pub const COMPARE_TITLE: &str = "Compare with";
pub const COMPARE_FIELD: &str = "Branch, tag or commit id";
pub const COMPARE: &str = "Compare";
pub const SWAP: &str = "Swap";
pub const FILES_DIFFER: &str = "Files that differ";
pub const ONLY_IN: &str = "Only in";
pub const NOT_A_REVISION: &str = "names no commit here.";
pub const SAME_REVISIONS: &str = "Both sides are the same commit: nothing differs.";
pub const LIMITED_TO: &str = "showing the newest";

// Worktrees, submodules, LFS, bare repositories
pub const WORKTREES: &str = "Worktrees";
pub const SUBMODULES: &str = "Submodules";
pub const WT_CURRENT: &str = "This window";
pub const WT_DETACHED: &str = "detached";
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
    "That branch is already checked out in a worktree: give a new branch name for this one.";
pub const WT_HELD_TITLE: &str = "This branch is open in another worktree";
pub const WT_ELSEWHERE: &str = "Checked out in another worktree:";
pub const SUB_UP_TO_DATE: &str = "Up to date";
pub const SUB_NOT_INIT: &str = "Not set up: Update downloads it";
pub const SUB_OUT_OF_DATE: &str = "At another commit than this repo records";
pub const SUB_CONFLICT: &str = "In conflict";
pub const SUB_DIRTY: &str = "has changes inside";
pub const SUB_OPEN: &str = "Open as its own repository";
pub const SUB_UPDATE: &str = "Update (check out the recorded commit)";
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
pub const BARE_BANNER: &str = "This is a bare repository: it has no working files, so staging, committing, checkout, pull and stashes are off. Branches, tags, history and push still work.";
pub const BARE_NO_WORK_TREE: &str = "Needs working files: this repository is bare.";

// Tabs, windows, palette, keyboard, settings, diff tools
pub const NEW_TAB: &str = "New tab";
pub const PIN: &str = "Pin";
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
pub const PALETTE_PLACEHOLDER: &str = "Type a command…";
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
pub const SET_PRIVATE_REFS: &str = "Show other tools' hidden refs";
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
pub const SETH_AUTO_CG: &str = "Builds a history index when loading is slow";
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

// Folder views with josh

pub const JOSH_OPEN_FOLDER: &str = "Open folder as its own repo";
pub const JOSH_SPLIT_FOLDER: &str = "Split folder into a new repo…";
pub const JOSH_COMBINED: &str = "Open several folders as one repo…";
pub const JOSH_INSTALL: &str = "Install folder views";
pub const JOSH_SHA1_ONLY: &str = "Folder views work only in SHA-1 repositories.";
pub const JOSH_NEEDED: &str =
    "Folder views are not installed. Install them in Settings, Repository.";
pub const JOSH_OPENING: &str = "Making the folder view…";
pub const JOSH_SECTION: &str = "Folder views";
pub const JOSH_PROGRAM: &str = "Folder view program";
pub const JOSH_VIEWS_NONE: &str = "No folder views of this repository yet.";
pub const JOSH_OPEN: &str = "Open";
pub const JOSH_CLEAR: &str = "Clear folder views";
pub const JOSH_CLEAR_TITLE: &str = "Clear folder views?";
pub const JOSH_CLEAR_BODY: &str = "Removes the folder views of this repository and the data kept for them, with any commits made in a view that were not written back. Branches, tags and files are not touched.";
pub const JOSH_CLEARED: &str = "Folder views cleared.";
pub const JOSH_FOLDERS: &str = "Folders, separated by commas (e.g. frontend, backend/api)";
pub const JOSH_SPLIT_TITLE: &str = "Split folder into a new repo";
pub const JOSH_SPLIT_FOLDER_FIELD: &str = "Folder";
pub const JOSH_SPLIT_DEST: &str = "New repository folder (must be empty or not exist)";
pub const JOSH_SPLIT_OK: &str = "Split";
pub const JOSH_SPLIT_DONE: &str = "Split into a new repository at";
pub const JOSH_COMBINED_TITLE: &str = "Open several folders as one repo";
pub const JOSH_NO_BRANCH: &str = "Check out a branch first: a folder view follows a branch.";
pub const JOSH_BAD_FOLDER: &str = "That folder can't be used for a view:";
pub const JOSH_UNSUPPORTED: &str =
    "A folder view can't use a folder with this name (use letters, digits, '.', '_', '-' and '/'):";
pub const JOSH_VIEW_OF: &str = "Folder view of";
pub const JOSH_UPDATE: &str = "Update from repo";
pub const JOSH_WRITE_BACK: &str = "Write back";
pub const JOSH_WRITTEN: &str = "Written back to the repository. Commits:";
pub const JOSH_NOTHING: &str = "Nothing to write back: the view has no new commits.";
pub const JOSH_UPDATED: &str = "The view was updated from the repository.";
pub const JOSH_CURRENT: &str = "The view is up to date.";
pub const JOSH_DIVERGED: &str = "Both the view and the repository have new commits in these folders: rebase the view onto the repository's ";

// Updates

pub const CMD_UPDATES: &str = "Updates";
pub const UPD_TITLE: &str = "Updates";
pub const UPD_BADGE_TIP: &str = "An update is waiting";
pub const UPD_CHECK_NOW: &str = "Check now";
pub const UPD_CHECKING: &str = "Checking…";
pub const UPD_NEVER: &str = "Not checked yet. Check now to look for new versions through gh.";
pub const UPD_NOTE: &str = "Nothing is installed until you confirm.";
pub const UPD_PROGRAM: &str = "Program";
pub const UPD_INSTALLED: &str = "Installed";
pub const UPD_LATEST: &str = "Latest";
pub const UPD_NOT_INSTALLED: &str = "Not installed";
pub const UPD_UNKNOWN: &str = "Unknown";
pub const UPD_UP_TO_DATE: &str = "Up to date";
pub const UPD_UPDATE: &str = "Update";
pub const UPD_INSTALL: &str = "Install";
pub const UPD_RUN: &str = "Check and update";
pub const UPD_GH_MISSING: &str =
    "Updates need the GitHub CLI. Install it from cli.github.com, then press Check now.";
pub const UPD_GH_SIGNED_OUT: &str = "Sign in to GitHub to look for updates.";
pub const UPD_CLAUDE: &str = "Claude Code";
pub const UPD_HOW_TO_INSTALL: &str = "How to install";
pub const UPD_SIGN_IN: &str = "Sign in";
pub const UPD_NO_RELEASE: &str = "No release has been published yet.";
pub const UPD_SELF_TITLE: &str = "Update Git-eze?";
pub const UPD_SELF_BODY: &str = "Downloads the release through gh, checks its SHA-256, replaces this program and restarts Git-eze. Open windows are closed and reopened from the session. Version:";
pub const UPD_SELF_BODY_MSI: &str = "Downloads the installer through gh, checks its SHA-256, then closes Git-eze and runs the installer (msiexec, with a progress bar). Open Git-eze again when it finishes; your windows come back from the session. Version:";
pub const UPD_SELF_OK: &str = "Update and restart";
pub const UPD_JOSH_TITLE: &str = "Install josh?";
pub const UPD_JOSH_BODY: &str = "Downloads josh from github.com/josh-project/josh releases through gh, checks its SHA-256 and puts it in Git-eze's tools folder. Version:";
pub const UPD_JOSH_DONE: &str = "josh is installed:";
pub const UPD_JOSH_NO_ASSET: &str =
    "josh publishes no download for this computer. See its install guide:";
pub const UPD_CMD_TITLE: &str = "Run this update command?";
pub const UPD_CMD_BODY: &str = "Git-eze will run exactly this command:";
pub const UPD_CMD_SHOW: &str = "Run this in a terminal (it needs administrator rights):";
pub const UPD_CMD_DONE: &str = "The update command finished:";
pub const UPD_WORKING: &str = "Working…";
pub const UPD_FAILED: &str = "The update did not happen:";
pub const SET_UPDATE_CHECK: &str = "Check for updates daily";

// Accounts per repository
pub const CMD_SWITCH_ACCOUNT: &str = "Switch GitHub account";
pub const ACCT_SWITCH_PLACEHOLDER: &str = "GitHub account for this repository...";
pub const ACCT_CURRENT: &str = "(this repository)";
pub const ACCT_FOLLOW_NOT_THERE: &str = "is not signed in to your terminals' gh, so they were left as they are. To let them follow, run in a terminal:";
pub const SET_TERMINALS_FOLLOW: &str = "Terminals follow the tab's account";
pub const ACCT_GITHUB: &str = "GitHub account";
pub const ACCT_DEFAULT: &str = "Your default account";
pub const ACCT_YOUR_GH: &str = "(your gh)";
// The undo timeline (N1a).
pub const CMD_TOGGLE_TIMELINE: &str = "Show or hide the undo timeline";
pub const TB_TIMELINE: &str = "Timeline";
pub const TL_TITLE: &str = "Undo timeline: everything that happened here, newest first";
pub const TL_EMPTY: &str = "Nothing has happened in this repository yet.";
pub const TL_PUT_BACK: &str = "Put it back";
pub const TL_PUT_BACK_TIP: &str = "Return to how things were before this, after you confirm";
pub const TL_PUT_BACK_TITLE: &str = "Put this back?";
pub const TL_DESC_RESET: &str = "The current branch moves back to this commit. Uncommitted changes are kept; git stops rather than overwrite them. A backup of where it is now is kept for 30 days.";
pub const TL_DESC_BRANCH: &str = "The branch is made again:";
pub const TL_DESC_STASH: &str = "The stash goes back on the stash list.";
pub const TL_SRC_REFLOG: &str = "git";
pub const TL_SRC_STASH: &str = "stash";
pub const TL_SRC_APP: &str = "app";
pub const TL_SRC_BACKUP: &str = "backup";
pub const SET_BACKUPS: &str = "Backups";
pub const SETH_BACKUPS: &str = "Before a reset, rebase, branch delete, stash drop or force-push, the app saves where things were, hidden from the branch list, for 30 days. They are listed in the timeline.";
pub const SETK_BACKUPS: &str = "backup refs safety undo timeline clear";
pub const BACKUPS_CLEAR: &str = "Clear backups";
pub const BACKUPS_CLEAR_TITLE: &str = "Clear this repository's backups?";
pub const BACKUPS_CLEAR_BODY: &str = "Every backup the app saved in this repository is removed. What they kept can then only be found in git's reflog, until git expires it.";
pub const BACKUPS_CLEARED: &str = "backup(s) cleared";

// The preview before a risky action (N1b).
pub const PV_SAFE: &str = "Nothing is lost, and no file conflicts.";
pub const PV_LOST: &str = "These commits will no longer be on any branch, remote branch or tag:";
pub const PV_LOST_REMOTE: &str =
    "These commits on the remote will be replaced and leave its branch:";
pub const PV_COMING_IN: &str = "These commits come in:";
pub const PV_COPIED: &str = "This commit is copied:";
pub const PV_REPLAYED: &str = "These commits are replayed onto the new base:";
pub const PV_CONFLICT: &str = "These files will conflict:";
pub const PV_MAY_CONFLICT: &str = "These files may conflict while replaying:";
pub const PV_STOPS_AT: &str = "The rebase will stop at commit";
pub const PV_MORE: &str = "more";
pub const PV_REMOTE_MOVED: &str = "Warning: the remote branch has changed since your last fetch. Someone else may have pushed; fetch and look before you overwrite it.";
pub const PV_FAILED: &str = "Could not work out what this would do:";
pub const MERGE_TITLE: &str = "Merge?";
pub const MERGE_OK: &str = "Merge";
pub const REBASE_ASK_TITLE: &str = "Rebase?";
pub const REBASE_OK: &str = "Rebase";
pub const RESET_TITLE: &str = "Reset?";
pub const RESET_OK: &str = "Reset";

pub const ACCT_ADD: &str = "Add account…";
pub const ACCT_ONE_PER_HOST: &str =
    "(off: glab keeps one sign-in per server in your system keyring, and this server has one)";
pub const ACCT_GIT_SIGNIN: &str = "Saved login";
pub const ACCT_GIT_NONE: &str = "(the credential helper's usual login)";
pub const ACCT_GIT_SSH: &str = "This repository signs in with SSH keys";
pub const ACCT_GIT_TITLE: &str = "Choose the saved login for this repository";
pub const ACCT_GIT_FIELD: &str = "User name of the saved login (blank: the usual one)";
pub const ACCT_GIT_PATH_FIELD: &str =
    "Tell logins apart by repository path on this host (yes / no)";
pub const ACCT_GIT_OK: &str = "Save to this repository";
pub const ACCT_IDENTITY: &str = "Name and email for commits";
pub const ACCT_IDENTITY_GLOBAL: &str = "Your usual name and email";
pub const ACCT_IDENTITY_TITLE: &str = "Commit identity for this repository";
pub const ACCT_NAME_FIELD: &str = "Name (blank: global)";
pub const ACCT_EMAIL_FIELD: &str = "Email (blank: global)";
pub const ACCT_CLEAR: &str = "Back to the usual sign-in";
pub const ACCT_CLEAR_TITLE: &str = "Remove this repository's own sign-in settings?";
pub const ACCT_CLEAR_BODY: &str = "Forgets the account and commit name chosen for this repository, and uses your usual GitHub account again. Nothing is signed out.";
pub const YES: &str = "yes";

// Settings: Accounts.
pub const ACCTS_HEADING: &str = "Accounts";
pub const ACCTS_NONE: &str = "No GitHub account is signed in.";
pub const ACCTS_EXPIRED: &str = "Sign-in expired";
pub const ACCTS_SIGN_OUT: &str = "Sign out";
pub const ACCTS_SIGN_OUT_TITLE: &str = "Sign out of GitHub?";
pub const ACCTS_SIGN_OUT_BODY: &str = "This computer forgets this account's sign-in. Sign out";
pub const ACCTS_SIGNED_OUT: &str = "Signed out.";
pub const ACCTS_USED_BY: &str = "Used by";
pub const ACCTS_UNUSED: &str = "Not used by a repo yet";
pub const ACCTS_USE_HERE: &str = "Use here";
pub const ACCTS_ADD_ACCOUNT: &str = "Add account";
// Toolbar: the short label under each icon (the tooltip carries the long name).
pub const TB_OPEN: &str = "Open";
pub const TB_OPEN_MENU: &str = "Open or clone…";
pub const TB_LOG: &str = "Log";
pub const TB_UPDATES: &str = "Updates";
pub const COL_GRAPH_COMPACT: &str = "Graph (drag to widen)";
pub const TOOLBAR_OPTIONS: &str = "More options…";
pub const PULL_TIP: &str = "Pull (fetch and merge)";
pub const PULL_OPTIONS: &str = "Pull options…";
pub const PUSH_OPTIONS: &str = "Push options…";
pub const STASH_OPTIONS: &str = "Stash options…";

// Zoom
pub const ZOOM_PILL_TIP: &str = "Zoom (Ctrl+0 resets)";

// The first-launch welcome and the empty window
pub const WELCOME_OF: &str = "of";
pub const WELCOME_NEXT: &str = "Next";
pub const WELCOME_BACK: &str = "Back";
pub const WELCOME_SKIP: &str = "Skip";
pub const WELCOME_FINISH: &str = "Finish";
pub const WELCOME_OPEN_TITLE: &str = "Open a repository";
pub const WELCOME_OPEN_BODY: &str =
    "Open a folder on this computer, or copy a repository from a server.";
pub const WELCOME_OPEN_FOLDER: &str = "Open folder…";
pub const WELCOME_CLONE: &str = "Clone…";
pub const WELCOME_OPENED: &str = "Opened";
pub const WELCOME_SIGNIN_TITLE: &str = "Sign in to GitHub";
pub const WELCOME_SIGNIN_BODY: &str = "Signing in lets you push, and see pull requests and checks.";
pub const WELCOME_SIGNIN: &str = "Sign in";
pub const WELCOME_GH_MISSING: &str =
    "Signing in needs the GitHub app for the terminal, which is not installed yet.";
pub const WELCOME_INSTALL_GH: &str = "Install it";
pub const WELCOME_THEME_TITLE: &str = "Pick a theme";
pub const WELCOME_THEME_BODY: &str = "You can change it any time in Settings.";
pub const WELCOME_GIT_MISSING: &str = "Git-eze needs Git, and it is not installed.";
pub const WELCOME_INSTALL_GIT: &str = "Install Git";
pub const WELCOME_RUN_IN_TERMINAL: &str = "Run this in a terminal:";
pub const WELCOME_INSTALLING: &str = "Installing…";
pub const WELCOME_INSTALLED: &str = "Installed. Restart Git-eze to use it.";
pub const CMD_SHOW_WELCOME: &str = "Show welcome again";
pub const KEY_ENTER: &str = "Enter";
pub const KEY_ESCAPE: &str = "Esc";

// Sign in to GitHub
pub const SI_TITLE: &str = "Sign in to GitHub";
pub const SI_WAY_TOKEN: &str = "Paste a token";
pub const SI_WAY_BROWSER: &str = "Sign in with the browser";
pub const SI_NEXT: &str = "Next";
pub const SI_BACK: &str = "Back";
pub const SI_DONE: &str = "Done";
pub const SI_TOKEN_LINE: &str = "Create a token on GitHub, then paste it here.";
pub const SI_OPEN_GITHUB: &str = "Open GitHub";
pub const SI_OPEN_TOKEN_PAGE: &str = "Open the token page";
pub const SI_NEEDS: &str = "This repo needs:";
/// The same line with no repository open: the token is for GitHub in general.
pub const SI_NEEDS_NO_REPO: &str = "The token allows:";
pub const SI_READ_WRITE: &str = "read and write";
pub const SI_READ: &str = "read-only";
pub const SI_NOTHING: &str = "nothing yet";
pub const SI_CHANGE: &str = "Change…";
pub const SI_TOKEN: &str = "Token";
pub const SI_PERMS_TITLE: &str = "What should this token allow?";
pub const SI_CODE: &str = "Enter this code on GitHub:";
pub const SI_COPY_CODE: &str = "Copy code";
pub const SI_CODE_COPIED: &str = "Code copied.";
pub const SI_STARTING: &str = "Starting…";
pub const SI_WAITING: &str = "Waiting for the browser…";
pub const SI_SIGNED_IN_AS: &str = "Signed in as";
pub const SI_PUSHES_USE: &str = "Pushes from this repo now use";
pub const SI_NEED_GH: &str = "GitHub sign-in needs the gh tool.";
pub const SI_INSTALL: &str = "Install";
pub const SI_CHECK_AGAIN: &str = "Check again";
pub const SI_CHECKING: &str = "Checking…";
pub const SI_INSTALL_STARTED: &str =
    "The installer is running in a terminal. When it finishes, press Check again.";
pub const SI_INSTALL_COPIED: &str =
    "Install command copied. Run it in a terminal, then press Check again.";
pub const SI_PROBLEM_PLAIN: &str =
    "The token is saved in a plain file, not your system's password store.";
pub const SI_PROBLEM_OTHER: &str = "GitHub is signed in as a different account.";
pub const SI_PROBLEM_NONE: &str = "The sign-in did not work.";
pub const SI_TOKEN_REFUSED: &str =
    "GitHub did not accept this token. Check that it was copied whole and has not expired.";
pub const SI_PROBLEM_ENV: &str = "A token set outside Git-eze is used instead:";
pub const SI_FIX_AGAIN: &str = "Sign in again";
pub const SI_USE: &str = "Use";
pub const SI_HERE: &str = "here";
pub const SI_HELPER_NOT_SET: &str = "Pushes from this repo could not be set to use this account.";
pub const SI_DETAILS: &str = "Details";
pub const SI_DETAIL_FOLDER: &str = "Account folder:";
pub const SI_DETAIL_STORE: &str = "Token kept in:";
pub const SI_DETAIL_INSTALL: &str = "Install command:";
pub const CMD_SIGN_IN: &str = "Sign in to GitHub…";
pub const TOK_COPY_LINK: &str = "Copy link";
pub const TOK_LINK_COPIED: &str = "Link copied.";
pub const TOK_PRESET_READ: &str = "Read only";
pub const TOK_PRESET_RW: &str = "Read and write";
pub const TOK_COPY_PERMS: &str = "Copy permissions";
pub const TOK_PERMS_COPIED: &str = "Permissions copied.";
pub const TOK_CHECKS_NOTE: &str = "Fine-grained tokens cannot read check runs made by other apps; workflow runs and commit statuses still show.";
pub const TOK_FEATURE_BROWSE: &str = "Browse, fetch and pull";
pub const TOK_FEATURE_PUSH: &str = "Push";
pub const TOK_FEATURE_VIEW_PRS: &str = "View pull requests";
pub const TOK_FEATURE_WRITE_PRS: &str = "Create, comment on, review or merge pull requests";
pub const TOK_FEATURE_READ_ISSUES: &str = "View issues";
pub const TOK_FEATURE_WRITE_ISSUES: &str = "Create or comment on issues";
pub const TOK_FEATURE_CHECKS: &str = "Actions and status checks";
pub const TOK_FEATURE_UPDATES: &str = "Releases and app updates";
pub const TOK_PASTE_HINT: &str = "Paste the token here";
pub const TOK_SIGN_IN: &str = "Sign in";
pub const TOK_SIGNING_IN: &str = "Signing in…";
pub const TOK_EMPTY: &str = "Paste a token first.";
pub const TOK_STORE_KEYRING: &str = "the system credential store";
pub const TOK_REFUSED_READ_ONLY: &str = "This account can only read.";
pub const TOK_REFUSED_NEEDS: &str = "needs";
pub const TOK_REFUSED_PUSH: &str = "Pushing";
pub const TOK_REFUSED_PR: &str = "Changing pull requests";
pub const TOK_REFUSED_ISSUE: &str = "Changing issues";
pub const TOK_REFUSED_OTHER: &str = "GitHub refused this change for want of a token permission.";
pub const TOK_REFUSED_FIX: &str =
    "Sign in again with a token that has that permission (Sign in to GitHub, Change…), made here:";

// Plain sentences for git failures the app recognises (`git::problem`, S4b). git's own text stays
// in the command log.
pub const ERR_NO_REMOTE: &str =
    "This repository isn't connected to a server yet. Publish it first.";
pub const ERR_BEHIND: &str =
    "The branch on the server has changes you don't have yet. Pull first, then push again.";
pub const ERR_STALE_LEASE: &str = "The branch on the server changed since you last fetched. Fetch, check what changed, then try again.";
pub const ERR_SIGN_IN: &str = "The server didn't accept your sign-in. Sign in again, then retry.";
pub const ERR_SSH_KEY: &str =
    "The server didn't accept your SSH key. Check that the key is added to your account.";
pub const ERR_NOT_FOUND: &str =
    "The repository wasn't found on the server. Check its address and that you can see it.";
pub const ERR_OFFLINE: &str = "Couldn't reach the server. Check your internet connection.";
pub const ERR_REMOTE_EXISTS: &str = "This repository already has a remote with that name.";
pub const ERR_NO_COMMITS: &str = "There's nothing to push yet. Make a commit first.";
pub const ERR_LOCAL_CHANGES: &str =
    "Your uncommitted changes would be overwritten. Commit or stash them first.";
pub const ERR_LOCKED: &str =
    "Another git program is working in this repository. Wait for it to finish, then try again.";

// Publish this repository (push with no remote, S4b).
pub const PUB_TITLE: &str = "Publish this repository";
pub const PUB_LINE: &str = "Put this repository on a server so you can push to it.";
pub const PUB_WAY_GITHUB: &str = "Create it on GitHub";
pub const PUB_WAY_URL: &str = "Use an existing remote address";
pub const PUB_NAME: &str = "Name";
pub const PUB_PRIVATE: &str = "Private (only you and people you invite can see it)";
pub const PUB_URL: &str = "Remote address";
pub const PUB_URL_HINT: &str = "https://github.com/you/project.git";
pub const PUB_PUBLISH: &str = "Publish";
pub const PUB_WORKING: &str = "Publishing…";
pub const PUB_NEED_NAME: &str = "Type a name using letters, digits, dashes or dots.";
pub const PUB_NEED_URL: &str = "Type the remote's address.";
pub const PUB_NAME_TAKEN: &str =
    "You already have a repository with that name on GitHub. Pick another name.";
pub const PUB_DONE: &str = "Published. Pushes from this branch now go to";

/// The object format as shown on the repository settings page: "SHA-1", "SHA-256", or git's
/// name for a format this build does not know, with a note that it is untested.
pub fn object_format(f: &crate::git::ObjectFormat) -> String {
    use crate::git::ObjectFormat;
    if f.is_untested() {
        return format!(
            "{} ({}-digit ids, {RS_FORMAT_UNTESTED})",
            f.name(),
            f.hex_len()
        );
    }
    match f {
        ObjectFormat::Sha256 => "SHA-256".into(),
        _ => "SHA-1".into(),
    }
}

// Invisible and unusual characters (N2k)

pub const SET_UNUSUAL: &str = "Show invisible and unusual characters";
pub const SETH_UNUSUAL: &str =
    "Zero-width and odd spaces, direction controls and look-alike letters show as small boxes";
pub const SETK_UNUSUAL: &str =
    "invisible whitespace unicode zero width nbsp bom bidi control confusable homoglyph";
pub const UNUSUAL_LOOKS_LIKE: &str = "looks like";

/// What a conflict card says about its two sides' layout (N2k).
pub fn unusual_layout(l: crate::app::unusual::Layout) -> &'static str {
    use crate::app::unusual::Layout::*;
    match l {
        MixedEndings => "Line endings are mixed (Windows and Unix) in this conflict.",
        EndingsDiffer => "The two versions use different line endings (Windows and Unix).",
        MixedIndent => "Tabs and spaces are mixed in the indentation here.",
        IndentDiffers => "One version indents with tabs, the other with spaces.",
    }
}

/// The short label drawn in an unusual character's box.
pub fn unusual_label(kind: crate::app::unusual::Kind, ch: char) -> String {
    use crate::app::unusual::Kind::*;
    match kind {
        ZeroWidthSpace => "ZWSP".into(),
        ZeroWidthNonJoiner => "ZWNJ".into(),
        ZeroWidthJoiner => "ZWJ".into(),
        WordJoiner => "WJ".into(),
        ByteOrderMark => "BOM".into(),
        NoBreakSpace => "NBSP".into(),
        SoftHyphen => "SHY".into(),
        Confusable => ch.to_string(),
        OtherSpace | Bidi | Control => crate::app::unusual::code_point(ch),
    }
}

/// The tooltip of an unusual character: its name and code point.
pub fn unusual_name(kind: crate::app::unusual::Kind, ch: char) -> String {
    use crate::app::unusual::Kind::*;
    let name = match kind {
        ZeroWidthSpace => "Zero-width space",
        ZeroWidthNonJoiner => "Zero-width non-joiner",
        ZeroWidthJoiner => "Zero-width joiner",
        WordJoiner => "Word joiner",
        ByteOrderMark => "Byte order mark",
        NoBreakSpace => "No-break space",
        OtherSpace => "Unicode space",
        Bidi => "Text direction control",
        Control => "Control character",
        SoftHyphen => "Soft hyphen",
        Confusable => "Look-alike letter",
    };
    let code = crate::app::unusual::code_point(ch);
    match crate::app::unusual::confusable(ch).filter(|_| kind == Confusable) {
        Some(a) => format!("{name} ({code}), {UNUSUAL_LOOKS_LIKE} \"{a}\""),
        None => format!("{name} ({code})"),
    }
}

// Editing a file in place (N2l)

pub const EDIT_FILE: &str = "Edit file";
pub const EDIT_FILE_TIP: &str = "Edit this file";
pub const OPEN_IN_EDITOR: &str = "Open in external editor";
pub const EDIT_SAVE_TIP: &str = "Save (Ctrl+S)";
pub const EDIT_BACK_TIP: &str = "Back to the diff";
pub const EDIT_UNSAVED: &str = "Unsaved";
pub const EDIT_SAVING: &str = "Saving…";
pub const CMD_EDIT_FILE: &str = "Edit the open file";
pub const CMD_SAVE_FILE: &str = "Save the edited file";
pub const CMD_BACK_TO_DIFF: &str = "Back to the diff";
pub const CMD_OPEN_IN_EDITOR: &str = "Open the file in an external editor";
pub const EDIT_LEAVE_TITLE: &str = "Save your changes?";
pub const EDIT_DISCARD: &str = "Discard";
pub const EDIT_CHANGED_TITLE: &str = "The file changed on disk";
pub const EDIT_OVERWRITE: &str = "Overwrite";
pub const EDIT_RELOAD: &str = "Reload";
pub const EDIT_RELOAD_TITLE: &str = "Reload and lose your edits?";
pub const EDIT_OUTSIDE: &str = "Only files inside the working folder can be edited.";
pub const EDIT_GIT_DIR: &str = "Git's own files can't be edited here.";
pub const EDIT_MISSING: &str =
    "This file isn't in the working folder, so there is nothing to edit.";
pub const EDIT_TOO_LARGE: &str = "This file is too large to edit here (over 2 MB).";
pub const EDIT_BINARY: &str = "This is a binary file, so it can't be edited here.";
pub const EDIT_NOT_UTF8: &str = "This file isn't UTF-8 text, so it can't be edited here.";
pub const EDIT_READ_FAILED: &str = "Couldn't read the file";
pub const EDIT_SAVE_FAILED: &str = "Couldn't save the file";
pub const EDIT_OPEN_FAILED: &str = "Couldn't open the file in another program";

/// The leave prompt's line: which file has changes not saved.
pub fn edit_leave_body(path: &str) -> String {
    format!("{path} has changes that aren't saved.")
}

pub fn edit_changed_body(path: &str) -> String {
    format!(
        "{path} was changed by another program since you opened it. Overwrite it with your version, reload the version on disk, or cancel and keep editing."
    )
}

pub fn edit_reload_body(path: &str) -> String {
    format!("Your unsaved edits to {path} will be thrown away and the version on disk shown.")
}

/// The one plain line for a file the editor will not open.
pub fn edit_refusal(r: &crate::app::file_edit::Refusal) -> String {
    use crate::app::file_edit::Refusal::*;
    match r {
        Outside => EDIT_OUTSIDE.into(),
        GitDir => EDIT_GIT_DIR.into(),
        Missing => EDIT_MISSING.into(),
        TooLarge => EDIT_TOO_LARGE.into(),
        Binary => EDIT_BINARY.into(),
        NotUtf8 => EDIT_NOT_UTF8.into(),
        Io(e) => format!("{EDIT_READ_FAILED}: {e}"),
    }
}

/// A file's kind in plain words ("PNG image", "ZIP archive").
pub fn fp_kind(kind: crate::app::file_preview::Kind) -> String {
    use crate::app::file_preview::Kind::*;
    match kind {
        Image(_) => format!("{} image", kind.name().to_uppercase()),
        Zip => "ZIP archive".into(),
        Tar => "TAR archive".into(),
        TarGz => "Compressed TAR archive".into(),
        Gzip => "Gzip file".into(),
        Pdf => "PDF document".into(),
        Mp4 => "MP4 video".into(),
        Matroska => "Matroska/WebM video".into(),
        LfsPointer => FP_LFS.into(),
        Executable => "Program or library".into(),
        Text => "Text".into(),
        Binary => "Binary file".into(),
    }
}

/// "12 files" in an archive, "20000+ files" when the list stopped early.
pub fn fp_files(n: usize, cut_short: bool) -> String {
    let plus = if cut_short { "+" } else { "" };
    if n == 1 && !cut_short {
        "1 file".into()
    } else {
        format!("{n}{plus} files")
    }
}

/// "12 pages" in a PDF.
pub fn fp_pages(n: u64) -> String {
    if n == 1 {
        "1 page".into()
    } else {
        format!("{n} pages")
    }
}

/// Why an archive's list could not be read.
pub fn fp_archive_error(e: crate::app::file_preview::archive::ArchiveError) -> &'static str {
    use crate::app::file_preview::archive::ArchiveError::*;
    match e {
        Truncated => "its file list is cut short",
        Damaged => "its file list can't be read",
    }
}

/// The line under a long archive list.
pub fn fp_more_entries(more: usize) -> String {
    if more > 0 {
        format!("and {more} more")
    } else {
        "The list stopped early: the archive is very large.".into()
    }
}

// AI assistance (plan `ai-assist`). Simple by default: one button where it is needed, a short
// preview before anything is sent, and the machinery only under More options.
pub const AI_MESSAGE: &str = "Write with AI";
pub const AI_MESSAGE_TIP: &str = "Suggests a message from your staged changes, using your own Claude Code. You edit it before committing.";
pub const AI_WRITING: &str = "Writing a message…";
pub const AI_PREVIEW_TITLE: &str = "Send to Claude?";
pub const AI_SEND: &str = "Send";
/// The one-time notice (D1), shown above the file list the first time.
pub const AI_NOTICE: &str = "Your staged changes go to Claude using your own Claude Code sign-in. Nothing is sent unless you ask.";
pub const AI_WILL_SEND: &str = "Sends";
pub const AI_HELD_BACK: &str = "Held back";
pub const AI_REASON_SECRET: &str = "looks like a secret";
pub const AI_REASON_IGNORED: &str = "ignored";
pub const AI_REASON_BINARY: &str = "binary";
pub const AI_REASON_LFS: &str = "large file storage";
pub const AI_REASON_TOO_LARGE: &str = "too large";
pub const AI_SUMMARY_ONLY: &str = "summary only";
pub const AI_NOTHING_TO_SEND: &str = "Nothing staged can be sent.";
pub const AI_NOT_INSTALLED: &str = "Claude Code is not installed.";
pub const AI_SIGNED_OUT: &str =
    "Claude Code is not signed in. Run claude auth login in a terminal.";
pub const AI_RATE_LIMITED: &str = "Claude is busy or you reached a limit. Try again later.";
pub const AI_BILLING: &str = "Claude refused because of billing or the cost limit.";
pub const AI_NO_ANSWER: &str = "Claude did not return a usable answer.";
pub const AI_TIMEOUT: &str = "Claude took too long and was stopped.";
pub const AI_COST: &str = "about";
pub const SET_AI: &str = "AI assistance";
pub const SETH_AI: &str = "Uses your own Claude Code, only when you ask.";
pub const SETK_AI: &str = "ai claude commit message suggest anthropic model";
pub const AI_STATUS_SIGNED_IN: &str = "Signed in to Claude as";
pub const AI_STATUS_NOT_FOUND: &str = "Claude Code is not installed.";
pub const AI_STATUS_SIGNED_OUT: &str = "Claude Code is not signed in.";
pub const SET_AI_CONVENTIONAL: &str = "Conventional Commits messages";
pub const SETH_AI_CONVENTIONAL: &str = "Messages like \"feat: add search\".";
pub const SET_AI_PROFILE: &str = "Claude account used by default";
pub const SET_AI_REPO_FOLDER: &str = "Let Claude read a repository's own instructions";
pub const SETH_AI_REPO_FOLDER: &str =
    "Runs in the repository folder, so its own Claude hooks and tools may run.";
pub const SET_AI_ADD: &str = "Another Claude account";
pub const SETH_AI_ADD: &str = "A terminal opens for you to sign in.";
pub const AI_ADD_BTN: &str = "Add account…";
pub const AI_EXISTING_BTN: &str = "Use a folder…";
pub const AI_PICK_FOLDER: &str = "Choose a Claude config folder";
pub const AI_ADDED: &str =
    "Finish signing in in the terminal. The account is ready when it says you are logged in.";
pub const SET_AI_DIY: &str = "Do it yourself";
pub const AI_STEP_CREATE: &str = "Create the account's folder";
pub const AI_STEP_POINT: &str = "Point Claude at it, for this window";
pub const AI_STEP_SIGNIN: &str = "Sign in (use --console for API billing)";
pub const AI_STEP_CHECK: &str = "Check it";
pub const AI_COPY: &str = "Copy";
pub const AI_DOCS: &str = "The same steps are in docs/ai-accounts.md.";
pub const SET_REPO_AI: &str = "AI for this repository";
pub const SETK_REPO_AI: &str = "ai claude off profile account";
pub const AI_REPO_DEFAULT: &str = "Default";
pub const AI_REPO_OFF: &str = "Off";
pub const AI_SUGGEST: &str = "Suggest with AI";
pub const AI_SUGGEST_TIP: &str = "Asks your own Claude Code for a resolution of each conflict. Nothing is saved until you accept.";
pub const AI_SUGGESTING: &str = "Asking Claude…";
pub const AI_SUGGESTED: &str = "Suggested";
pub const AI_LOW_CONFIDENCE: &str = "Claude is unsure: check this one";
pub const AI_ACCEPT: &str = "Accept suggestion";
pub const AI_RESOLVE_ALL: &str = "Resolve all with AI";
pub const AI_RESOLVE_ALL_TITLE: &str = "Save the file with Claude's suggestions?";
pub const AI_RESOLVE_ALL_OK: &str = "Save";
pub const AI_CONFLICT_NOTICE: &str = "This file's conflicts and the lines around them go to Claude using your own Claude Code sign-in. Nothing is sent unless you ask.";
pub const AI_EXPLAIN: &str = "Explain";
pub const AI_EXPLAIN_TIP: &str =
    "Asks your own Claude Code what went wrong. Only the command and git's message are sent.";
pub const AI_EXPLAINING: &str = "Asking Claude…";
pub const AI_EXPLAIN_TITLE: &str = "What went wrong";
pub const AI_ERROR_NOTICE: &str =
    "The failed command and git's message go to Claude using your own Claude Code sign-in.";
pub const AI_COPY_CLOSE: &str = "Copy";
pub const AI_REVIEW: &str = "Review staged changes with AI";
pub const AI_REVIEW_TITLE: &str = "Review";
pub const AI_REVIEWING: &str = "Reviewing…";
pub const AI_NO_FINDINGS: &str = "Claude found nothing to point out.";
pub const AI_EXPLAIN_COMMIT: &str = "Explain this commit with AI";
pub const AI_EXPLAIN_COMMIT_TITLE: &str = "About this commit";
pub const AI_NO_COMMIT: &str = "Select a commit first.";
pub const AI_NOTICE_ANY: &str =
    "This goes to Claude using your own Claude Code sign-in. Nothing is sent unless you ask.";
pub const AI_READING: &str = "Reading…";
pub const AI_NOT_NOW: &str = "Not now";
pub const AI_SHOW_FULL: &str = "Show full text";
pub const AI_HIDE_FULL: &str = "Hide full text";
pub const AI_PR_TIP: &str = "Writes the title and description from this branch's commits and changes, using your own Claude Code. You edit them before creating.";
pub const AI_BRANCH_SUGGEST: &str = "Suggest names";
pub const AI_BRANCH_TIP: &str =
    "Type what the work is about, then ask your own Claude Code for names. Click one to use it.";
pub const AI_BRANCH_SENDS: &str = "what you typed and your branch prefixes";
pub const AI_BRANCH_NEED_TEXT: &str = "Type a few words about the work first.";
pub const AI_BRANCH_NONE: &str = "Claude's names are all taken or not allowed. Try other words.";
pub const AI_STASH_TIP: &str = "Writes a short message from your changes, using your own Claude Code. You edit it before stashing.";
pub const AI_NOTHING_CHANGED: &str = "There are no changes that can be sent.";
pub const AI_REBASE_PLAN: &str = "Suggest a plan with AI";
pub const AI_REBASE_TIP: &str = "Asks your own Claude Code how to tidy these commits. Nothing changes until you use the plan and press Start.";
pub const AI_REBASE_SENDS: &str = "the subjects and file counts of these commits";
pub const AI_PLAN_TITLE: &str = "Claude's plan";
pub const AI_PLAN_USE: &str = "Use this plan";
pub const AI_PLAN_DISMISS: &str = "Dismiss";
pub const AI_PLAN_DROP: &str = "suggests dropping this; it is kept for you to decide";
pub const AI_PLAN_CHANGED: &str = "The list no longer matches Claude's plan.";
pub const AI_RELEASE_NOTES: &str = "Write release notes with AI";
pub const AI_RELEASE_TITLE: &str = "Release notes";
pub const AI_RELEASE_NOTICE: &str = "The messages of the commits since the selected commit (or the latest tag) go to Claude using your own Claude Code sign-in. Nothing is sent unless you ask.";
pub const AI_NO_RANGE: &str = "Select the commit the notes start after, or add a tag.";
pub const AI_NO_COMMITS: &str = "There are no commits in that range.";
pub const AI_USE_MESSAGE: &str = "Use this message";
pub const AI_DISCARD: &str = "Discard";
pub const AI_DRAFT_HINT: &str = "Claude's suggestion: use it to put it in the box.";
pub const AI_DISCARD_MESSAGE: &str = "Discard the AI suggestion";

// Drag and drop in the graph (N2b)

pub const DND_TITLE: &str = "What should happen?";
pub const PUSH_SIGNIN_OFFER: &str = "Sign in to GitHub for this repo?";
pub const FORGE_GIT_LOGIN_NEEDED: &str = "This provider needs a saved Git login with API access.";
pub const FORGE_GIT_LOGIN_CHOOSE: &str = "Choose saved Git login";
pub const DND_BODY: &str = "Each choice shows what it would do before it runs.";
pub const DND_NEEDS_BRANCH: &str =
    "Check out a branch first: a drop changes the checked-out branch.";
pub const DND_NOTHING: &str = "Nothing to do there: drop onto a different branch.";
pub const CHERRY_PICK_TITLE: &str = "Cherry-pick?";
pub const CHERRY_PICK_OK: &str = "Cherry-pick";

pub fn drop_merge(from: &str, into: &str) -> String {
    format!("Merge {from} into {into}")
}

pub fn drop_checkout_merge(from: &str, into: &str) -> String {
    format!("Check out {into} and merge {from}")
}

pub fn drop_checkout_rebase(branch: &str, onto: &str) -> String {
    format!("Check out {branch} and rebase onto {onto}")
}

pub fn drop_rebase(branch: &str, onto: &str) -> String {
    format!("Rebase {branch} onto {onto}")
}

pub fn drop_cherry_pick(branch: &str, onto: &str) -> String {
    format!("Cherry-pick {branch}'s last commit onto {onto}")
}

pub fn drop_cherry_pick_body(branch: &str) -> String {
    format!("Copy the last commit of {branch} onto the current branch.")
}

// Stacked branches (N2a)

pub const STACK_MARK: &str = "Make a stack ending here";
pub const STACK_REBASE: &str = "Rebase the whole stack";
pub const STACK_PUSH: &str = "Push the whole stack";
pub const STACK_CRS: &str = "Open a pull request per layer";
pub const STACK_FORGET: &str = "Stop treating as a stack";
pub const STACK_NO_BASE: &str = "No main branch found to build a stack on.";
pub const STACK_NOT_A_CHAIN: &str =
    "These branches are not one on top of the other, so they cannot be a stack.";
pub const STACK_REBASE_TITLE: &str = "Rebase the whole stack?";
pub const STACK_REBASE_OK: &str = "Rebase";
pub const STACK_PUSH_TITLE: &str = "Push the whole stack?";
pub const STACK_PUSH_OK: &str = "Push";

pub fn stack_marked(branches: &[String]) -> String {
    format!("Stack: {}", branches.join(" → "))
}

pub fn stack_rebase_body(base: &str, branches: &[String]) -> String {
    format!(
        "Replay {} on top of {base}. Each branch is backed up first.",
        branches.join(", ")
    )
}

pub fn stack_push_body(remote: &str, branches: &[String]) -> String {
    format!(
        "Push {} to {remote}, replacing what is there only if nobody else pushed since.",
        branches.join(", ")
    )
}

pub fn stack_opened(made: usize, layers: usize) -> String {
    format!("{made} new pull request(s); {layers} layer(s) in the stack.")
}

// Commit message help (N2g)

pub const CMD_PICK_COMMIT_TYPE: &str = "Choose the commit type";
pub const CMD_INSERT_ISSUE_KEY: &str = "Add the issue key from the branch name";
pub const CMD_USE_TEMPLATE: &str = "Use the commit template";
pub const COMMIT_TYPE_PLACEHOLDER: &str = "Choose a commit type…";
pub const COMMIT_NO_KEY: &str = "This branch's name has no issue key (like ABC-123).";
pub const COMMIT_NO_TEMPLATE: &str = "Git has no commit template set for this repository.";
pub const COMMIT_TEMPLATE_KEPT: &str =
    "The description already has text, so the template was not put in.";

// Saved views (N2f)

pub const VIEWS: &str = "Views";
pub const VIEWS_TIP: &str = "Saved sets of filters for this repository";
pub const VIEW_SAVE: &str = "Save these filters as a view…";
pub const VIEW_SAVE_TITLE: &str = "Save as a view";
pub const VIEW_NAME_FIELD: &str = "Name, like \"my branches\"";
pub const VIEW_NAME_NEEDED: &str = "Type a name to save the view.";
pub const CMD_SWITCH_VIEW: &str = "Switch to a saved view";
pub const CMD_SAVE_VIEW: &str = "Save the filters as a view";
pub const VIEW_PLACEHOLDER: &str = "Choose a saved view…";

pub fn view_saved(name: &str) -> String {
    format!("Saved the view \"{name}\".")
}

pub fn view_delete(name: &str) -> String {
    format!("Delete \"{name}\"")
}

// What happened here? (N2d)

pub const WHY_TITLE: &str = "What happened here?";
pub const CMD_WHAT_HAPPENED: &str = "What happened here?";
pub const WHY_UNCOMMITTED: &str = "This line is not committed yet.";
pub const WHY_NO_CHANGE: &str = "No pull request found for the last change.";
pub const WHY_HISTORY: &str = "Every change to this line, newest first:";
pub const WHY_OPEN_CHANGE: &str = "Open the pull request";

pub fn why_heading(path: &str, line: u32) -> String {
    format!("{path}, line {line}")
}

pub fn why_last(author: &str, when: &str, subject: &str) -> String {
    format!("Last changed by {author}, {when}: {subject}")
}

pub fn why_change(n: u64, title: &str) -> String {
    if title.is_empty() {
        format!("Brought in by pull request #{n}")
    } else {
        format!("Brought in by pull request #{n}: {title}")
    }
}

// Guided bisect (N2h)

pub const BISECT_MARK_BAD: &str = "Bisect: this commit has the problem";
pub const BISECT_MARK_GOOD: &str = "Bisect: this commit is fine";
pub const BISECT_PICK_GOOD: &str =
    "Now right-click a commit without the problem: \"Bisect: this commit is fine\".";
pub const BISECT_PICK_BAD: &str =
    "Now right-click a commit with the problem: \"Bisect: this commit has the problem\".";
pub const CMD_BISECT_GOOD: &str = "Bisect: the commit being tested is fine";
pub const CMD_BISECT_BAD: &str = "Bisect: the commit being tested has the problem";
pub const CMD_BISECT_SKIP: &str = "Bisect: skip the commit being tested";
pub const CMD_BISECT_RUN: &str = "Bisect: let a test command decide";
pub const CMD_BISECT_STOP: &str = "Bisect: stop and go back";
pub const BISECT_GOOD: &str = "Fine";
pub const BISECT_BAD: &str = "Has the problem";
pub const BISECT_SKIP: &str = "Skip";
pub const BISECT_RUN: &str = "Run a test…";
pub const BISECT_STOP: &str = "Stop";
pub const BISECT_STOP_TITLE: &str = "Stop the bisect?";
pub const BISECT_STOP_BODY: &str =
    "The marks so far are dropped and the branch you started on is checked out again.";
pub const BISECT_RUN_TITLE: &str = "Let a test command decide";
pub const BISECT_RUN_FIELD: &str =
    "Command: exit 0 when fine, 125 to skip, anything else for the problem";
pub const BISECT_RUNNING: &str = "Bisecting…";
pub const BISECT_BAD_COMMAND: &str = "Type the command to run.";

pub fn bisect_status(remaining: usize, steps: usize, testing: &str) -> String {
    format!("Bisecting: {remaining} commits left, about {steps} more steps. Testing {testing}.")
}

pub fn bisect_found(commit: &str) -> String {
    format!("Found the first commit with the problem: {commit}.")
}

// Review in the app (N3a)
pub const LINE_COMMENTS: &str = "Comments on lines";
pub const LINE_COMMENTS_NONE: &str = "No comments on lines yet.";
pub const OUTDATED: &str = "outdated";
pub const SUGGESTED_CHANGE: &str = "Suggested a change";
pub const CMD_COMMENT_ON_LINE: &str = "Comment on the selected lines";
pub const CMD_SUGGEST_CHANGE: &str = "Suggest a change to the selected lines";
pub const LINE_COMMENT_TITLE: &str = "Comment on these lines";
pub const SUGGEST_TITLE: &str = "Suggest a change";
pub const REPLY_TITLE: &str = "Reply to this comment";
pub const REPLY_TIP: &str = "Reply";
pub const SUGGEST_PLACEHOLDER: &str = "Edit the lines as they should be";
pub const COMMENT_NEEDS_TEXT: &str = "Write the comment first.";
pub const REVIEW_OPEN_FROM_PR: &str =
    "Open a file from the pull request's \"Files changed\" to comment on its lines.";
pub const REVIEW_PICK_NEW_LINE: &str = "Pick a line that is in the new version.";

// Notifications (N3b)
pub const NOTE_APP: &str = "Git-eze";
pub const TB_NOTES: &str = "Alerts";
pub const CMD_NOTICES: &str = "Show notifications";
pub const NOTES_TITLE: &str = "Notifications";
pub const NOTES_NONE: &str =
    "Nothing yet. Review requests, failed checks and merges of your pull requests show here.";
pub const NOTES_CLEAR: &str = "Clear all";
pub const NOTE_REVIEW_REQUESTED: &str = "Review requested";
pub const NOTE_CHECK_FAILED: &str = "A check failed";
pub const NOTE_MERGED: &str = "Merged";
pub const SET_OS_NOTES: &str = "System notifications";
pub const SETH_OS_NOTES: &str =
    "Also show review requests, failed checks and merges outside the app";
pub const SETK_OS_NOTES: &str = "notifications bell alerts toast desktop review checks merged";

// Large repositories (N3c)
pub const CMD_SPARSE: &str = "Choose folders to check out";
pub const CMD_TUNES: &str = "Make git faster in this repository";
pub const SPARSE_TITLE: &str = "Choose folders to check out";
pub const SPARSE_PLACEHOLDER: &str = "One folder per line, for example src/app";
pub const SPARSE_TOPS: &str = "Folders at the top:";
pub const SPARSE_ON: &str = "Only these folders (and the files at the top) are checked out:";
pub const SPARSE_OFF: &str =
    "Every file is checked out. List folders to check out only those (and the files at the top).";
pub const SPARSE_SET: &str = "Check out these";
pub const SPARSE_ALL: &str = "Check out everything";
pub const SPARSE_GO: &str = "Change";
pub const SPARSE_CONFIRM: &str =
    "Files outside these folders leave the work folder; their history stays. Check out only:";
pub const SPARSE_ALL_CONFIRM: &str = "Every file of the repository is checked out again.";
pub const SPARSE_BAD: &str = "Not a folder of this repository:";
pub const SPARSE_NONE: &str = "List at least one folder.";
pub const SPARSE_DONE: &str = "The checked-out folders changed.";
pub const TUNE_TITLE: &str = "Make git faster here";
pub const TUNE_NONE: &str = "Nothing to change: git is already set up well for this repository.";
pub const TUNE_MONITOR: &str = "Watch for file changes";
pub const TUNE_MONITOR_WHY: &str = "git keeps a small helper running that notices changed files, so status no longer reads every folder.";
pub const TUNE_MANY_FILES: &str = "Settings for many files";
pub const TUNE_MANY_FILES_WHY: &str = "A smaller staging file and a cache of untracked files: faster status and commits in big trees.";
pub const TUNE_ON: &str = "Turn on";
pub const TUNE_CONFIRM: &str = "Changes this repository's own git settings only:";
pub const TUNE_DONE: &str = "Turned on for this repository.";
pub const TUNE_NOTICE: &str =
    "This repository is large: \"Make git faster in this repository\" (in the palette) can help.";
pub const CLONE_PARTIAL: &str = "Download file contents only when needed";
pub const CLONE_SPARSE: &str = "Start with only the files at the top (choose folders later)";

// Commit signing (N3d)
pub const CMD_SIGNING: &str = "Set up commit signing";
pub const SIGNING_TITLE: &str = "Sign your commits";
pub const SIGNING_ON: &str =
    "Your commits are signed here. Pick a key to sign with a different one.";
pub const SIGNING_OFF: &str =
    "Signed commits show others they really came from you. Pick the key to sign with:";
pub const SIGNING_NO_KEYS: &str = "No SSH or GPG key found on this computer. Create one (for example with ssh-keygen), then come back.";
pub const SIGNING_EVERYWHERE: &str = "For all my repositories";
pub const SIGNING_GO: &str = "Turn on signing";
pub const SIGNING_CONFIRM: &str = "Sign every new commit with";
pub const SIGNING_HERE: &str = "In this repository only.";
pub const SIGNING_ALL: &str = "In all your repositories.";
pub const SIGNING_DONE: &str = "New commits are signed.";
pub const SIG_VERIFIED: &str = "Signed and verified";
pub const SIG_UNVERIFIED: &str = "Signed, not verified";
pub const SIG_BAD: &str = "Bad signature";
pub const SIG_BY: &str = "by";

// Workspaces (N3e)
pub const CMD_WORKSPACES: &str = "Workspaces…";
pub const CMD_SAVE_WORKSPACE: &str = "Save this window's repositories as a workspace";
pub const WS_TITLE: &str = "Workspaces";
pub const WS_NONE: &str =
    "No workspaces yet. Open the repositories you work on together, then save them as one.";
pub const WS_OPEN: &str = "Open";
pub const WS_STATUS: &str = "Status";
pub const WS_REMOVE: &str = "Remove";
pub const WS_REMOVE_TITLE: &str = "Remove this workspace?";
pub const WS_REMOVE_BODY: &str = "Only the list goes; the repositories stay where they are.";
pub const WS_SAVE: &str = "Save this window's repositories";
pub const WS_SAVE_GO: &str = "Save";
pub const WS_NAME: &str = "Name";
pub const WS_NAME_NEEDED: &str = "Give the workspace a name.";
pub const WS_NOTHING_OPEN: &str = "Open a repository first.";
pub const WS_DETACHED: &str = "no branch";
pub const WS_CLEAN: &str = "nothing changed";
pub const WS_FETCH_ALL: &str = "Fetch all";
pub const WS_FETCHING: &str = "Fetching every repository of the workspace…";

pub fn ws_repos(n: usize) -> String {
    if n == 1 {
        "1 repository".into()
    } else {
        format!("{n} repositories")
    }
}

pub fn ws_changed(n: usize) -> String {
    if n == 1 {
        "1 file changed".into()
    } else {
        format!("{n} files changed")
    }
}

pub fn ws_saved(name: &str) -> String {
    format!("Saved the workspace \"{name}\".")
}

pub fn ws_fetched(ok: usize, failed: usize) -> String {
    if failed == 0 {
        format!("Fetched {}.", ws_repos(ok))
    } else {
        format!("Fetched {}; {failed} could not be fetched.", ws_repos(ok))
    }
}

/// Bitbucket Cloud provider name.
pub const FORGE_BITBUCKET: &str = "Bitbucket";

/// The delete-branch dialog's warning: how many commits only this branch holds.
pub fn del_lost(n: usize) -> String {
    let what = if n == 1 {
        "1 commit is"
    } else {
        &format!("{n} commits are")
    };
    format!("{what} only on this branch and will be lost (a backup is kept for 30 days):")
}

/// The second confirmation before deleting a branch whose commits are merged nowhere.
pub fn force_delete_desc(n: usize) -> String {
    if n == 1 {
        "This branch has 1 commit that is not merged anywhere. Deleting it anyway can lose that commit."
            .to_string()
    } else {
        format!(
            "This branch has {n} commits that are not merged anywhere. Deleting it anyway can lose them."
        )
    }
}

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
