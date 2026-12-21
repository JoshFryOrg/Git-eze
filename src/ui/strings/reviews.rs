//! The words of the pull request and issue views' later phases: the comment box, issue filters,
//! the pending review, pickers, CI logs and merging.

// The comment box under a conversation
pub const COMMENT_BOX_SEND: &str = "Comment";
pub const COMMENT_BOX_HINT: &str = "Ctrl+Enter sends";
pub const CMD_SEND_COMMENT: &str = "Send the comment";

// Issue filters
pub const ISSUE_OPEN: &str = "Open";
pub const ISSUE_CLOSED: &str = "Closed";
pub const ISSUE_MINE: &str = "Mine";
pub const ISSUE_OPEN_TIP: &str = "Open issues";
pub const ISSUE_CLOSED_TIP: &str = "The most recently closed issues";
pub const ISSUE_MINE_TIP: &str = "Open issues you wrote or are assigned to";
pub const CMD_ISSUE_OPEN: &str = "Issues: open";
pub const CMD_ISSUE_CLOSED: &str = "Issues: closed";
pub const CMD_ISSUE_MINE: &str = "Issues: mine";
pub const NO_ISSUES_HERE: &str = "No issues here.";

// The pending review (D4)
pub const REVIEW_SUBMIT: &str = "Submit review";
pub const REVIEW_SUBMIT_COMMENT: &str = "Send comments";
pub const REVIEW_SUBMIT_APPROVE: &str = "Send and approve";
pub const REVIEW_SUBMIT_CHANGES: &str = "Send and ask for changes";
pub const REVIEW_DISCARD: &str = "Throw away waiting comments";
pub const REVIEW_SUBMIT_TITLE: &str = "Submit your review";
pub const REVIEW_SUMMARY_PH: &str = "A summary for the author (optional, Markdown)";
pub const REVIEW_SENT: &str = "Review sent.";
pub const REVIEW_DISCARDED: &str = "Waiting comments thrown away.";

/// "3 comments waiting to be sent as one review".
pub fn review_pending_count(n: usize) -> String {
    if n == 1 {
        "1 comment waiting to be sent as one review".into()
    } else {
        format!("{n} comments waiting to be sent as one review")
    }
}

// Commits, files and checks tabs
pub const COMMIT_UNFOLD_TIP: &str = "Show the whole message";
pub const COMMIT_FOLD_TIP: &str = "Show the first line only";
pub const RERUN_FAILED_JOBS: &str = "Re-run failed";

// Labels, assignees, reviewers, closing and comment edits (phase 5)
pub const EDIT: &str = "Edit";
pub const PICK_LABELS: &str = "Labels";
pub const PICK_ASSIGNEES: &str = "Assignees";
pub const PICK_REVIEWERS: &str = "Ask for reviews";
pub const PICK_FILTER_PH: &str = "Find…";
pub const PICK_SAVE: &str = "Save";
pub const PICK_LOADING: &str = "Reading the choices…";
pub const PICK_NONE: &str = "Nothing matches.";
pub const PICK_LABELS_MENU: &str = "Labels…";
pub const PICK_ASSIGNEES_MENU: &str = "Assignees…";
pub const PICK_REVIEWERS_MENU: &str = "Ask for reviews…";
pub const PR_CLOSE: &str = "Close without merging";
pub const PR_REOPEN: &str = "Reopen";
pub const PR_CLOSE_TITLE: &str = "Close this pull request without merging?";
pub const PR_CLOSE_BODY: &str = "Its branch and commits stay; you can reopen it later.";
pub const EDIT_COMMENT_TITLE: &str = "Edit your comment";
pub const EDIT_COMMENT_TIP: &str = "Edit your comment";

// CI run logs (phase 6, D8)
pub const LOG_FIND_PH: &str = "Find in the log";
pub const LOG_LOADING: &str = "Reading the log…";
pub const LOG_FULL_IN_BROWSER: &str = "Open full log in browser";
pub const RUN_CANCEL: &str = "Stop";
pub const RUN_AGAIN: &str = "Run all again";
pub const VIEW_RUN_LOG: &str = "Show log";

// Creating and merging (phase 7)
pub const PR_ASSIGNEES_PH: &str = "Assignees (optional, comma-separated)";

// Pictures in pull request and issue text (D1).
pub const SET_BODY_PICTURES: &str = "Pictures in pull requests and issues";
pub const SETH_BODY_PICTURES: &str = "Fetched through gh or glab, signed in as you";
pub const SETK_BODY_PICTURES: &str = "images screenshots attachments privacy pictures";
