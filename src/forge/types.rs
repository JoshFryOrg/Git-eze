//! The neutral types every [`Forge`](super::Forge) backend speaks. Each backend parses its CLI's
//! own JSON into its own structs (`github::model`, `gitlab::model`) and converts them into these
//! with `From`; a field it has no value for stays empty. Names follow the glossary: a "change
//! request" is GitHub's pull request and GitLab's merge request, a "check run" a workflow run or a
//! pipeline. Words that come from a fixed set (a state, a review decision) use the constants
//! below, whatever the provider called them.

/// A change request's state words.
pub mod state {
    pub const OPEN: &str = "OPEN";
    pub const CLOSED: &str = "CLOSED";
    pub const MERGED: &str = "MERGED";
}

/// Somebody's copy of a repository on their provider's server.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Fork {
    /// `owner/name`.
    #[serde(rename = "full_name")]
    pub repo: String,
    #[serde(rename = "clone_url")]
    pub https: String,
    #[serde(rename = "ssh_url")]
    pub ssh: String,
}

/// Review decision and review state words.
pub mod review {
    pub const APPROVED: &str = "APPROVED";
    pub const CHANGES_REQUESTED: &str = "CHANGES_REQUESTED";
    pub const REVIEW_REQUIRED: &str = "REVIEW_REQUIRED";
    pub const COMMENTED: &str = "COMMENTED";
}

/// A check's outcome, as one value the UI can show with an icon and a word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CheckState {
    /// No checks at all.
    #[default]
    None,
    /// Only skipped or neutral checks.
    Neutral,
    Pass,
    Pending,
    Fail,
}

/// The state of a set of checks: any failure wins, then anything still running, then a pass.
pub fn rollup(states: impl IntoIterator<Item = CheckState>) -> CheckState {
    states.into_iter().max().unwrap_or(CheckState::None)
}

/// An account on the provider.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForgeUser {
    pub login: String,
}

impl ForgeUser {
    pub fn new(login: impl Into<String>) -> Self {
        Self {
            login: login.into(),
        }
    }
}

/// A user or team asked to review.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reviewer {
    /// A user's login; empty for a team.
    pub login: String,
    /// A team's name; empty for a user.
    pub team: String,
}

impl Reviewer {
    /// The login of a user, or the team's name.
    pub fn who(&self) -> &str {
        if self.login.is_empty() {
            &self.team
        } else {
            &self.login
        }
    }
}

/// One open change request, as listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeRequest {
    pub number: u64,
    pub title: String,
    pub author: ForgeUser,
    pub assignees: Vec<ForgeUser>,
    /// One of [`state`].
    pub state: String,
    pub is_draft: bool,
    /// One of [`review`] (`APPROVED`, `CHANGES_REQUESTED`, `REVIEW_REQUIRED`) or empty.
    pub review_decision: String,
    pub review_requests: Vec<Reviewer>,
    /// Its checks rolled up; `None` when the provider's list does not say.
    pub checks_state: CheckState,
    pub head_branch: String,
    pub head_sha: String,
    pub base_branch: String,
    /// The head branch lives in a fork.
    pub from_fork: bool,
    pub url: String,
    pub updated_at: String,
}

impl ChangeRequest {
    pub fn checks(&self) -> CheckState {
        self.checks_state
    }

    /// `login` is asked to review it (a team request is not matched: who is in it is unknown).
    pub fn wants_review_from(&self, login: &str) -> bool {
        !login.is_empty()
            && self
                .review_requests
                .iter()
                .any(|r| r.login.eq_ignore_ascii_case(login))
    }

    /// `login` is one of its assignees.
    pub fn assigned_to(&self, login: &str) -> bool {
        !login.is_empty()
            && self
                .assignees
                .iter()
                .any(|a| a.login.eq_ignore_ascii_case(login))
    }

    /// The local branch this change request is for: its head branch, unless it comes from a fork.
    pub fn local_branch(&self) -> Option<&str> {
        (!self.from_fork).then_some(self.head_branch.as_str())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommitAuthor {
    pub login: String,
    pub name: String,
    pub email: String,
}

/// One commit of a change request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeCommit {
    pub id: String,
    pub subject: String,
    /// The message after its first line, trimmed; empty when there is none.
    pub body: String,
    pub authors: Vec<CommitAuthor>,
    pub date: String,
}

/// One file a change request touches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeFile {
    pub path: String,
    pub additions: u64,
    pub deletions: u64,
}

/// One reviewer's latest review.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Review {
    pub author: ForgeUser,
    /// One of [`review`], or the provider's own word lower-cased.
    pub state: String,
}

/// What one entry of a conversation is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TimelineKind {
    /// A comment on the change request or issue as a whole.
    #[default]
    Comment,
    /// A submitted review; its state is one of [`review`] or the provider's word lower-cased.
    Review(String),
}

/// One entry of a change request's or an issue's conversation, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimelineItem {
    /// The provider's id of a comment, for editing it; empty where it cannot be edited (a
    /// review).
    pub id: String,
    pub kind: TimelineKind,
    pub author: ForgeUser,
    /// Markdown as written; may be empty (an approval with no words).
    pub body: String,
    /// When it was written, RFC 3339.
    pub created_at: String,
    /// Edited after it was written.
    pub edited: bool,
    pub url: String,
}

/// One issue in full (the in-app issue view).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IssueDetail {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub author: ForgeUser,
    /// [`state::OPEN`] or [`state::CLOSED`].
    pub state: String,
    pub labels: Vec<String>,
    pub assignees: Vec<ForgeUser>,
    pub created_at: String,
    pub comments: Vec<TimelineItem>,
    pub url: String,
}

/// What a label, assignee, comment edit or state change acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    ChangeRequest(u64),
    Issue(u64),
}

impl Item {
    pub fn number(self) -> u64 {
        match self {
            Item::ChangeRequest(n) | Item::Issue(n) => n,
        }
    }
}

/// One of the repository's labels, with the colour its provider keeps for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LabelInfo {
    pub name: String,
    /// Six hex digits, no `#`; empty when the provider gives none.
    pub color: String,
}

/// Names to add and to take away, for labels, assignees and reviewers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub add: Vec<String>,
    pub remove: Vec<String>,
}

impl Change {
    /// What turns `before` into `after`, keeping each list in `after`'s order.
    pub fn between(before: &[String], after: &[String]) -> Change {
        Change {
            add: after
                .iter()
                .filter(|a| !before.contains(a))
                .cloned()
                .collect(),
            remove: before
                .iter()
                .filter(|b| !after.contains(b))
                .cloned()
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.add.is_empty() && self.remove.is_empty()
    }
}

/// A new issue.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewIssue {
    pub title: String,
    pub body: String,
}

/// One change request in full.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeRequestDetail {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub author: ForgeUser,
    pub state: String,
    pub is_draft: bool,
    pub review_decision: String,
    pub review_requests: Vec<Reviewer>,
    pub reviews: Vec<Review>,
    pub labels: Vec<String>,
    pub assignees: Vec<ForgeUser>,
    pub commits: Vec<ChangeCommit>,
    pub files: Vec<ChangeFile>,
    pub head_branch: String,
    pub head_sha: String,
    pub base_branch: String,
    pub base_sha: String,
    pub from_fork: bool,
    /// The provider's own word for whether it can merge (`MERGEABLE`, `can_be_merged`, ...).
    pub mergeable: String,
    pub url: String,
}

/// One check of a change request (a job, an app's check, a commit status).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    /// The workflow or pipeline stage it belongs to; may be empty.
    pub pipeline: String,
    pub state: CheckState,
    pub link: String,
    pub description: String,
}

impl Check {
    pub fn check_state(&self) -> CheckState {
        self.state
    }
}

/// One CI run for a commit: a GitHub workflow run, a GitLab pipeline.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckRun {
    /// The id a re-run is asked for with.
    pub id: u64,
    /// The workflow's or pipeline's name.
    pub pipeline: String,
    pub title: String,
    pub state: CheckState,
    pub branch: String,
    pub head_sha: String,
    pub url: String,
    pub attempt: u32,
}

impl CheckRun {
    pub fn check_state(&self) -> CheckState {
        self.state
    }
}

/// One job of a CI run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunJob {
    /// The id its log is read with.
    pub id: u64,
    pub name: String,
    /// The stage it runs in (GitLab); empty where the provider has none.
    pub stage: String,
    pub state: CheckState,
    pub url: String,
}

/// A job's whole log as shown (D8: every line, drawn in a virtual list), terminal colour
/// codes taken out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobLog {
    pub lines: Vec<String>,
}

impl JobLog {
    /// Pure: strips colour codes and carriage-return redraws; every line is kept.
    pub fn from_text(text: &str) -> JobLog {
        let lines = text
            .lines()
            .map(|l| {
                let l = strip_ansi(l);
                // A progress line redrawn with \r shows only its last state.
                l.rsplit('\r').next().unwrap_or_default().to_string()
            })
            .collect();
        JobLog { lines }
    }
}

/// Text without terminal escape sequences (colours, cursor moves).
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            // CSI: ESC [ parameters final-byte (@ to ~).
            Some('[') => {
                chars.next();
                for n in chars.by_ref() {
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            }
            // OSC: ESC ] ... BEL or ESC \.
            Some(']') => {
                chars.next();
                while let Some(n) = chars.next() {
                    if n == '\u{7}' {
                        break;
                    }
                    if n == '\u{1b}' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            Some(_) => {
                chars.next();
            }
            None => {}
        }
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub author: ForgeUser,
    pub labels: Vec<String>,
    /// Who it is assigned to, where the list gives it.
    pub assignees: Vec<ForgeUser>,
    pub url: String,
    pub updated_at: String,
    /// The parent issue's number, where the provider has sub-issues (GitHub) and one is set.
    pub parent: Option<u64>,
}

/// One published (or draft) release.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub name: String,
    pub url: String,
    pub published_at: String,
    pub draft: bool,
    pub prerelease: bool,
}

/// What "Start a change request" sends. The body reaches the CLI as a file so any text
/// survives; the title is one argument.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewChangeRequest {
    pub head: String,
    pub base: String,
    pub title: String,
    pub body: String,
    pub draft: bool,
    pub reviewers: Vec<String>,
    pub labels: Vec<String>,
    /// People to assign, where the provider takes them on creation.
    pub assignees: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeMethod {
    Merge,
    Squash,
    Rebase,
}

impl MergeMethod {
    pub const ALL: [MergeMethod; 3] =
        [MergeMethod::Merge, MergeMethod::Squash, MergeMethod::Rebase];
}

/// Gitea's draft convention (D3, C): a title starting `WIP:` or `[WIP]`.
pub fn wip_title(title: &str) -> bool {
    let t = title.trim_start().to_ascii_uppercase();
    t.starts_with("WIP:") || t.starts_with("[WIP]")
}

/// `title` with Gitea's draft prefix added (`draft`) or taken off.
pub fn with_wip(title: &str, draft: bool) -> String {
    let t = title.trim_start();
    let bare = if wip_title(t) {
        let cut = if t.starts_with('[') { 5 } else { 4 };
        t[cut..].trim_start()
    } else {
        t
    };
    if draft {
        format!("WIP: {bare}")
    } else {
        bare.to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewKind {
    Approve,
    RequestChanges,
}

/// A review gathered in the app and sent as one (D4): its comments on lines, a summary, and an
/// optional verdict (`None` sends the comments only).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewReview {
    pub verdict: Option<ReviewKind>,
    /// The summary; may be empty (asking for changes needs one on most providers).
    pub body: String,
    /// The head commit the comments were made against.
    pub commit: String,
    pub comments: Vec<NewReviewComment>,
}

/// A commit message's body: everything after the first line, trimmed.
pub fn message_body(message: &str) -> String {
    message
        .split_once('\n')
        .map(|(_, rest)| rest.trim().to_string())
        .unwrap_or_default()
}

/// One comment on a line of a change request's diff (N3a).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReviewComment {
    pub id: u64,
    pub author: ForgeUser,
    pub path: String,
    /// The line in the new version it is on; `None` once the line is gone (outdated).
    pub line: Option<u32>,
    pub body: String,
    pub created_at: String,
    /// The comment this one answers, if any.
    pub in_reply_to: Option<u64>,
    pub url: String,
    /// The provider's own id of the thread the comment is in, where replies go to the thread
    /// rather than to a comment (a GitLab discussion, an Azure DevOps thread); empty otherwise.
    pub thread: String,
}

impl ReviewComment {
    /// The replacement text of a suggested change in this comment, if it holds one.
    pub fn suggestion(&self) -> Option<String> {
        suggestion_of(&self.body)
    }
}

/// What "Comment on this line" sends. `body` reaches the CLI as a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewReviewComment {
    pub path: String,
    /// The first line of the range in the new version (equal to `line` for one line).
    pub start_line: u32,
    pub line: u32,
    pub body: String,
    /// The head commit the comment is made against.
    pub commit: String,
}

/// A suggested change's comment body: the note, then the replacement lines in a `suggestion`
/// block (the form GitHub, GitLab and Gitea all turn into an "apply" button). A replacement that
/// itself holds three backticks is fenced with four.
pub fn suggestion_body(note: &str, replacement: &str) -> String {
    let fence = if replacement.contains("```") {
        "````"
    } else {
        "```"
    };
    let mut out = String::new();
    if !note.trim().is_empty() {
        out.push_str(note.trim_end());
        out.push_str("\n\n");
    }
    out.push_str(fence);
    out.push_str("suggestion\n");
    out.push_str(replacement.trim_end_matches('\n'));
    out.push('\n');
    out.push_str(fence);
    out.push('\n');
    out
}

/// The replacement text of the first `suggestion` block in a comment body.
pub fn suggestion_of(body: &str) -> Option<String> {
    let mut lines = body.lines();
    let fence = loop {
        let l = lines.next()?.trim_start();
        let ticks = l.chars().take_while(|c| *c == '`').count();
        if ticks >= 3 && l[ticks..].trim() == "suggestion" {
            break "`".repeat(ticks);
        }
    };
    let mut out = Vec::new();
    for l in lines {
        if l.trim() == fence {
            return Some(out.join("\n"));
        }
        out.push(l);
    }
    None
}

#[cfg(test)]
mod review_tests {
    use super::*;

    #[test]
    fn a_change_says_what_to_add_and_take_away() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let c = Change::between(&s(&["a", "b"]), &s(&["b", "c"]));
        assert_eq!((c.add, c.remove), (s(&["c"]), s(&["a"])));
        assert!(Change::between(&s(&["a"]), &s(&["a"])).is_empty());
        assert_eq!(Item::Issue(4).number(), 4);
    }

    #[test]
    fn logs_lose_colours_and_keep_every_line() {
        assert_eq!(strip_ansi("\u{1b}[31mred\u{1b}[0m ok"), "red ok");
        assert_eq!(strip_ansi("a\u{1b}]0;title\u{7}b"), "ab");
        let text = (1..=5)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let log = JobLog::from_text(&text);
        assert_eq!(log.lines.len(), 5);
        assert_eq!(log.lines[4], "line 5");
        let big = (1..=50_000).map(|i| format!("l{i}\n")).collect::<String>();
        assert_eq!(JobLog::from_text(&big).lines.len(), 50_000);
        let small = JobLog::from_text("50%\r100%\ndone");
        assert_eq!(small.lines, ["100%", "done"]);
    }

    #[test]
    fn gitea_drafts_are_a_wip_title() {
        assert!(wip_title("WIP: thing") && wip_title("[wip] thing") && !wip_title("Wipe it"));
        assert_eq!(with_wip("Fix", true), "WIP: Fix");
        assert_eq!(with_wip("WIP: Fix", true), "WIP: Fix");
        assert_eq!(with_wip("[WIP] Fix", false), "Fix");
        assert_eq!(with_wip("Fix", false), "Fix");
    }

    #[test]
    fn a_message_body_is_what_follows_its_first_line() {
        assert_eq!(message_body("Fix it\n\nBecause.\n"), "Because.");
        assert_eq!(message_body("Only a subject"), "");
    }

    #[test]
    fn a_suggestion_round_trips_through_its_comment_body() {
        let b = suggestion_body("Use the constant", "let x = MAX;\n");
        assert_eq!(b, "Use the constant\n\n```suggestion\nlet x = MAX;\n```\n");
        assert_eq!(suggestion_of(&b).as_deref(), Some("let x = MAX;"));
        let tricky = suggestion_body("", "a\n```\nb");
        assert!(tricky.starts_with("````suggestion\n"));
        assert_eq!(suggestion_of(&tricky).as_deref(), Some("a\n```\nb"));
        assert_eq!(suggestion_of("just words"), None);
        let empty = suggestion_body("Delete this line", "");
        assert_eq!(suggestion_of(&empty).as_deref(), Some(""));
    }
}
