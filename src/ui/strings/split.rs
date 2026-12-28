//! The words of splitting the uncommitted changes into several commits (`ui::tab::split_commits`).

use super::Text;
use crate::msg;

pub const SC_OPEN: Text = Text::new("sc-open");
pub const SC_BUTTON: Text = Text::new("sc-button");
pub const SC_BUTTON_TIP: Text = Text::new("sc-button-tip");
pub const SC_NOTICE: Text = Text::new("sc-notice");
pub const SC_NOT_SENT: Text = Text::new("sc-not-sent");
pub const SC_ASKING: Text = Text::new("sc-asking");
pub const SC_HELP: Text = Text::new("sc-help");
pub const SC_CREATE: Text = Text::new("sc-create");
pub const SC_CREATING: Text = Text::new("sc-creating");
pub const SC_CONFIRM_TITLE: Text = Text::new("sc-confirm-title");
pub const SC_LEFT_OUT: Text = Text::new("sc-left-out");
pub const SC_NO_MESSAGE: Text = Text::new("sc-no-message");
pub const SC_EMPTY: Text = Text::new("sc-empty");
pub const SC_MESSAGE: Text = Text::new("sc-message");
pub const SC_MOVE: Text = Text::new("sc-move");
pub const SC_NEW: Text = Text::new("sc-new");
pub const SC_MERGE: Text = Text::new("sc-merge");
pub const SC_MERGE_TIP: Text = Text::new("sc-merge-tip");
pub const SC_DROP: Text = Text::new("sc-drop");
pub const SC_DROP_TIP: Text = Text::new("sc-drop-tip");
pub const SC_UP_TIP: Text = Text::new("sc-up-tip");
pub const SC_DOWN_TIP: Text = Text::new("sc-down-tip");
pub const SC_NOTHING: Text = Text::new("sc-nothing");
pub const SC_UNFINISHED: Text = Text::new("sc-unfinished");
pub const SC_CONFLICTS: Text = Text::new("sc-conflicts");
pub const SC_CHANGED: Text = Text::new("sc-changed");
pub const SC_WRITE_MESSAGE: Text = Text::new("sc-write-message");

pub fn sc_commits(n: usize) -> String {
    msg!("sc-commits", n)
}

pub fn sc_changes(n: usize) -> String {
    msg!("sc-changes", n)
}

pub fn sc_part(n: usize, of: usize) -> String {
    msg!("sc-part", n, of)
}

pub fn sc_commit(n: usize, subject: &str) -> String {
    match subject.is_empty() {
        true => msg!("sc-commit", n),
        false => format!("{n}. {subject}"),
    }
}

pub fn sc_confirm(commits: usize, left: usize) -> String {
    match left {
        0 => msg!("sc-confirm", commits),
        _ => format!(
            "{} {}",
            msg!("sc-confirm", commits),
            msg!("sc-confirm-left", left)
        ),
    }
}

/// Why it stopped, after how many of them.
pub fn sc_stopped(made: usize, of: usize, why: &str) -> String {
    msg!("sc-stopped", made, of, why)
}

pub fn sc_more_lines(n: usize) -> String {
    msg!("sc-more-lines", n)
}
