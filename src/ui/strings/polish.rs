//! The words of 0.1.6's finding, lists and looks.

use super::Text;
use crate::msg;

// Finding branches and commits in the palette

pub const FIND_ANYTHING: Text = Text::new("find-anything");
pub const FIND_BRANCH: Text = Text::new("find-branch");
pub const FIND_COMMANDS: Text = Text::new("find-commands");
pub const FIND_BRANCHES: Text = Text::new("find-branches");
pub const FIND_COMMITS: Text = Text::new("find-commits");
pub const CMD_SWITCH_BRANCH: Text = Text::new("cmd-switch-branch");

// Whole folders of the file lists

pub const STAGE_FOLDER: Text = Text::new("stage-folder");
pub const UNSTAGE_FOLDER: Text = Text::new("unstage-folder");

// "Pull all" in a workspace

pub const WS_PULL_ALL: Text = Text::new("ws-pull-all");
pub const WS_PULL_ALL_TIP: Text = Text::new("ws-pull-all-tip");
pub const WS_UP_TO_DATE: Text = Text::new("ws-up-to-date");
pub const WS_LEFT_PAUSED: Text = Text::new("ws-left-paused");
pub const WS_LEFT_NO_BRANCH: Text = Text::new("ws-left-no-branch");
pub const WS_LEFT_NO_UPSTREAM: Text = Text::new("ws-left-no-upstream");
pub const WS_LEFT_CHANGES: Text = Text::new("ws-left-changes");

pub fn ws_moved(commits: u32) -> String {
    msg!("ws-moved", commits)
}

pub fn ws_left_diverged(ahead: u32, behind: u32) -> String {
    msg!("ws-left-diverged", ahead, behind)
}

pub fn ws_left_failed(why: &str) -> String {
    msg!("ws-left-failed", why)
}

// Uncommitted changes: the graph's top row, the line above a shown commit, a tab's mark

pub const UNCOMMITTED: Text = Text::new("uncommitted");
pub const UNCOMMITTED_VIEW: Text = Text::new("uncommitted-view");

pub fn staged_count(n: usize) -> String {
    msg!("staged-count", n)
}

pub fn uncommitted_files(n: usize) -> String {
    msg!("uncommitted-files", n)
}

// The commit button: what it will do, or why it can't

pub const COMMIT_NOTHING: Text = Text::new("commit-nothing");
pub const COMMIT_CONFLICTS_FIRST: Text = Text::new("commit-conflicts-first");
pub const COMMIT_STAGE_FIRST: Text = Text::new("commit-stage-first");
pub const COMMIT_MESSAGE_FIRST: Text = Text::new("commit-message-first");

pub fn commit_files(n: usize) -> String {
    msg!("commit-files", n)
}

// Long lines in a diff

pub const CMD_WRAP_LINES: Text = Text::new("cmd-wrap-lines");
pub const WRAP_LINES_TIP: Text = Text::new("wrap-lines-tip");
