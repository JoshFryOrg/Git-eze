//! The words of the pull request and issue views' later phases: the comment box, issue filters,
//! the pending review, pickers, CI logs and merging.

use super::Text;
use crate::msg;

// The comment box under a conversation
pub const COMMENT_BOX_SEND: Text = Text::new("comment-box-send");
pub const COMMENT_BOX_HINT: Text = Text::new("comment-box-hint");
pub const CMD_SEND_COMMENT: Text = Text::new("cmd-send-comment");

// Issue filters
pub const ISSUE_OPEN: Text = Text::new("issue-open");
pub const ISSUE_CLOSED: Text = Text::new("issue-closed");
pub const ISSUE_MINE: Text = Text::new("issue-mine");
pub const ISSUE_OPEN_TIP: Text = Text::new("issue-open-tip");
pub const ISSUE_CLOSED_TIP: Text = Text::new("issue-closed-tip");
pub const ISSUE_MINE_TIP: Text = Text::new("issue-mine-tip");
pub const CMD_ISSUE_OPEN: Text = Text::new("cmd-issue-open");
pub const CMD_ISSUE_CLOSED: Text = Text::new("cmd-issue-closed");
pub const CMD_ISSUE_MINE: Text = Text::new("cmd-issue-mine");
pub const NO_ISSUES_HERE: Text = Text::new("no-issues-here");

// The pending review (D4)
pub const REVIEW_SUBMIT: Text = Text::new("review-submit");
pub const REVIEW_SUBMIT_APPROVE: Text = Text::new("review-submit-approve");
pub const REVIEW_SUBMIT_CHANGES: Text = Text::new("review-submit-changes");
pub const REVIEW_DISCARD: Text = Text::new("review-discard");
pub const REVIEW_SUBMIT_TITLE: Text = Text::new("review-submit-title");
pub const REVIEW_SUMMARY_PH: Text = Text::new("review-summary-ph");
pub const REVIEW_SENT: Text = Text::new("review-sent");
pub const REVIEW_DISCARDED: Text = Text::new("review-discarded");

/// "3 comments waiting to be sent as one review".
pub fn review_pending_count(n: usize) -> String {
    msg!("review-pending-count", n)
}

// Commits, files and checks tabs
pub const COMMIT_UNFOLD_TIP: Text = Text::new("commit-unfold-tip");
pub const COMMIT_FOLD_TIP: Text = Text::new("commit-fold-tip");
pub const RERUN_FAILED_JOBS: Text = Text::new("rerun-failed-jobs");

// Labels, assignees, reviewers, closing and comment edits (phase 5)
pub const EDIT: Text = Text::new("edit");
pub const PICK_LABELS: Text = Text::new("pick-labels");
pub const PICK_ASSIGNEES: Text = Text::new("pick-assignees");
pub const PICK_REVIEWERS: Text = Text::new("pick-reviewers");
pub const PICK_FILTER_PH: Text = Text::new("pick-filter-ph");
pub const PICK_SAVE: Text = Text::new("pick-save");
pub const PICK_LOADING: Text = Text::new("pick-loading");
pub const PICK_NONE: Text = Text::new("pick-none");
pub const PR_CLOSE: Text = Text::new("pr-close");
pub const PR_REOPEN: Text = Text::new("pr-reopen");
pub const PR_CLOSE_TITLE: Text = Text::new("pr-close-title");
pub const PR_CLOSE_BODY: Text = Text::new("pr-close-body");
pub const EDIT_COMMENT_TITLE: Text = Text::new("edit-comment-title");
pub const EDIT_COMMENT_TIP: Text = Text::new("edit-comment-tip");

// CI run logs (phase 6, D8)
pub const LOG_FIND_PH: Text = Text::new("log-find-ph");
pub const LOG_LOADING: Text = Text::new("log-loading");
pub const LOG_FULL_IN_BROWSER: Text = Text::new("log-full-in-browser");
pub const RUN_CANCEL: Text = Text::new("run-cancel");
pub const RUN_AGAIN: Text = Text::new("run-again");
pub const VIEW_RUN_LOG: Text = Text::new("view-run-log");

// Creating and merging (phase 7)
pub const PR_ASSIGNEES_PH: Text = Text::new("pr-assignees-ph");

// Pictures in pull request and issue text (D1).
pub const SET_BODY_PICTURES: Text = Text::new("set-body-pictures");
pub const SETH_BODY_PICTURES: Text = Text::new("seth-body-pictures");
pub const SETK_BODY_PICTURES: Text = Text::new("setk-body-pictures");
