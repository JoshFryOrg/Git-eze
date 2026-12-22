//! The words of 0.1.6's finding, lists and looks.

// Finding branches and commits in the palette

pub const FIND_ANYTHING: &str = "Type a command, a branch or a commit…";
pub const FIND_BRANCH: &str = "Type a branch to switch to…";
pub const FIND_COMMANDS: &str = "Commands";
pub const FIND_BRANCHES: &str = "Switch to a branch";
pub const FIND_COMMITS: &str = "Show a commit";
pub const CMD_SWITCH_BRANCH: &str = "Switch to a branch…";

// Whole folders of the file lists

pub const STAGE_FOLDER: &str = "Stage this folder";
pub const UNSTAGE_FOLDER: &str = "Unstage this folder";

// "Pull all" in a workspace

pub const WS_PULL_ALL: &str = "Pull all";
pub const WS_PULL_ALL_TIP: &str =
    "Brings each repository up to date when nothing needs merging. The rest are left as they are.";
pub const WS_PULLING: &str = "Pulling every repository of the workspace…";
pub const WS_PULLED_TITLE: &str = "Pulled";
pub const WS_UP_TO_DATE: &str = "already up to date";
pub const WS_LEFT_PAUSED: &str = "left as it was: an operation is paused there";
pub const WS_LEFT_NO_BRANCH: &str = "left as it was: it is not on a branch";
pub const WS_LEFT_NO_UPSTREAM: &str = "left as it was: its branch has nothing to pull from";
pub const WS_LEFT_CHANGES: &str = "left as it was: your uncommitted changes are in the way";

pub fn ws_moved(commits: u32) -> String {
    if commits == 1 {
        "took 1 commit".into()
    } else {
        format!("took {commits} commits")
    }
}

pub fn ws_left_diverged(ahead: u32, behind: u32) -> String {
    format!("left as it was: both sides have new commits ({ahead} yours, {behind} theirs)")
}

pub fn ws_left_failed(why: &str) -> String {
    format!("left as it was: {why}")
}

// Uncommitted changes: the graph's top row, the line above a shown commit, a tab's mark

pub const UNCOMMITTED: &str = "Uncommitted changes";
pub const UNCOMMITTED_VIEW: &str = "View";

pub fn staged_count(n: usize) -> String {
    format!("{n} staged")
}

pub fn uncommitted_files(n: usize) -> String {
    if n == 1 {
        "1 uncommitted file".into()
    } else {
        format!("{n} uncommitted files")
    }
}

// The commit button: what it will do, or why it can't

pub const COMMIT_NOTHING: &str = "Nothing to commit";
pub const COMMIT_CONFLICTS_FIRST: &str = "Resolve the conflicts first";
pub const COMMIT_STAGE_FIRST: &str = "Stage a file first";
pub const COMMIT_MESSAGE_FIRST: &str = "Write a message first";

pub fn commit_files(n: usize) -> String {
    if n == 1 {
        "Commit 1 file".into()
    } else {
        format!("Commit {n} files")
    }
}

// Long lines in a diff

pub const CMD_WRAP_LINES: &str = "Wrap long lines in the diff";
pub const WRAP_LINES_TIP: &str = "Wrap lines";
