//! The words of splitting the uncommitted changes into several commits (`ui::tab::split_commits`).

pub const SC_OPEN: &str = "Split into several commits with AI";
pub const SC_BUTTON: &str = "Split up";
pub const SC_BUTTON_TIP: &str =
    "AI suggests how to split all your changes, staged or not, into several commits. You decide.";
pub const SC_NOTICE: &str = "All your uncommitted changes, staged or not, go to Claude using your own Claude Code sign-in. Nothing is sent unless you ask.";
pub const SC_NOT_SENT: &str = "None of your changes can be sent.";
pub const SC_ASKING: &str = "Grouping your changes";
pub const SC_TITLE: &str = "Split into commits";
pub const SC_HELP: &str = "Made from top to bottom. Nothing is committed until you create them.";
pub const SC_CREATE: &str = "Create commits";
pub const SC_CREATING: &str = "Creating commits";
pub const SC_CONFIRM_TITLE: &str = "Create these commits?";
pub const SC_LEFT: &str = "Stays uncommitted";
pub const SC_LEFT_OUT: &str = "Leave uncommitted";
pub const SC_NO_MESSAGE: &str = "No message yet";
pub const SC_EMPTY: &str = "Nothing in it, so it won't be made";
pub const SC_MESSAGE: &str = "Message";
pub const SC_MOVE: &str = "Move to";
pub const SC_NEW: &str = "A new commit";
pub const SC_MERGE: &str = "Join with above";
pub const SC_MERGE_TIP: &str = "Put its changes and message in the commit before it (M)";
pub const SC_DROP: &str = "Leave out";
pub const SC_DROP_TIP: &str = "Don't make this commit; its changes stay uncommitted (Delete)";
pub const SC_UP_TIP: &str = "Make it earlier (Alt+Up)";
pub const SC_DOWN_TIP: &str = "Make it later (Alt+Down)";
pub const SC_NOTHING: &str = "There is nothing to commit.";
pub const SC_UNFINISHED: &str = "Finish or cancel what is in progress first.";
pub const SC_CONFLICTS: &str = "Resolve the files in conflict first.";
pub const SC_CHANGED: &str = "Your files or the branch changed since, so nothing was committed. The list is up to date again: check it, then create the commits.";
pub const SC_WRITE_MESSAGE: &str = "Write a message for every commit first.";

pub fn sc_commits(n: usize) -> String {
    match n {
        1 => "1 commit".into(),
        n => format!("{n} commits"),
    }
}

pub fn sc_changes(n: usize) -> String {
    match n {
        1 => "1 change".into(),
        n => format!("{n} changes"),
    }
}

pub fn sc_part(n: usize, of: usize) -> String {
    format!("part {n} of {of}")
}

pub fn sc_commit(n: usize, subject: &str) -> String {
    match subject.is_empty() {
        true => format!("Commit {n}"),
        false => format!("{n}. {subject}"),
    }
}

pub fn sc_confirm(commits: usize, left: usize) -> String {
    let made = format!("This makes {} on this branch.", sc_commits(commits));
    match left {
        0 => made,
        1 => format!("{made} 1 change stays uncommitted."),
        n => format!("{made} {n} changes stay uncommitted."),
    }
}

/// Why it stopped, after how many of them.
pub fn sc_stopped(made: usize, of: usize, why: &str) -> String {
    format!(
        "Made {made} of {of} commits, then stopped. Everything else is still uncommitted.\n{why}"
    )
}

pub fn sc_more_lines(n: usize) -> String {
    format!("{n} more lines")
}
