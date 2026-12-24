//! What the app says it is doing, and then that it has done it. One line per action, so every
//! action says something of its own (`ui::tab::activity`).

/// An action's words while it runs and once it is done, and the button that started it (its
/// id), which spins meanwhile. What it acts on ("topic") goes after the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Doing {
    pub now: &'static str,
    pub done: &'static str,
    pub button: &'static str,
    pub dims: Dims,
}

/// The sections an action is about to change, dimmed until they are up to date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dims {
    Nothing,
    /// The file lists and the commit box on the right.
    Changes,
    /// The branches, the graph and the changes: the branch or its commits move.
    All,
}

impl Doing {
    const fn new(now: &'static str, done: &'static str) -> Self {
        Self {
            now,
            done,
            button: "",
            dims: Dims::Nothing,
        }
    }

    const fn on(mut self, button: &'static str) -> Self {
        self.button = button;
        self
    }

    const fn dims(mut self, dims: Dims) -> Self {
        self.dims = dims;
        self
    }

    /// The words for a long command, which is started with its running label.
    pub fn long(label: &'static str) -> Self {
        LONG.iter()
            .find(|d| d.now == label)
            .copied()
            .unwrap_or(Self::new(label, super::DONE))
    }
}

/// The long commands whose button or finished words are worth naming.
const LONG: &[Doing] = &[
    Doing::new(super::FETCHING, super::FETCHED).on("fetch"),
    Doing::new(super::PULLING, super::PULLED)
        .on("pull-main")
        .dims(Dims::All),
    Doing::new(super::PUSHING, super::PUSHED).on("push-main"),
    Doing::new(super::COMMITTING, "Committed")
        .on("commit")
        .dims(Dims::Changes),
    Doing::new(super::COMMITTING_AND_PUSHING, super::COMMITTED_AND_PUSHED)
        .on("commit")
        .dims(Dims::Changes),
    Doing::new(super::SC_ASKING, "Changes grouped").on("ai-split"),
    Doing::new(super::SC_CREATING, "Commits created")
        .on("split-create")
        .dims(Dims::All),
    Doing::new(super::MERGING, "Merged").dims(Dims::All),
    Doing::new(super::REBASING, "Commits rewritten").dims(Dims::All),
    Doing::new(super::CATCHING_UP, "Caught up").dims(Dims::All),
    Doing::new(super::DELETING_BRANCH, "Branch deleted"),
    Doing::new(super::CREATING_PR, "Created"),
    Doing::new(super::PUB_WORKING, "Published"),
];

pub const DOING: Doing = Doing::new(super::WORKING, super::DONE);

// Branches and tags
pub const SWITCHING: Doing = Doing::new("Switching to", "Switched to").dims(Dims::All);
pub const CREATING_BRANCH: Doing = Doing::new("Creating branch", "Created branch").on("branch");
pub const RENAMING_BRANCH: Doing = Doing::new("Renaming to", "Renamed to");
pub const RESETTING_BRANCH: Doing = Doing::new("Replacing", "Replaced").dims(Dims::All);
pub const LINKING_BRANCH: Doing = Doing::new("Linking to the server", "Linked to the server");
pub const CREATING_TAG: Doing = Doing::new("Creating tag", "Created tag");
pub const DELETING_TAG: Doing = Doing::new("Deleting tag", "Deleted tag");
pub const ADDING_REMOTE: Doing = Doing::new("Adding", "Added");
pub const REMOVING_REMOTE: Doing = Doing::new("Removing", "Removed");
pub const STARTING_RUN: Doing = Doing::new("Starting", "Started");
pub const SAVING_STACK: Doing = Doing::new("Saving the stack", "Stack saved");

// The working tree
pub const STAGING: Doing = Doing::new("Staging", "Staged");
pub const UNSTAGING: Doing = Doing::new("Unstaging", "Unstaged");
pub const DISCARDING: Doing = Doing::new("Discarding", "Discarded").dims(Dims::Changes);
pub const APPLYING_LINES: Doing = Doing::new("Applying the lines", "Lines applied");
pub const IGNORING: Doing =
    Doing::new("Updating .gitignore", "Updated .gitignore").dims(Dims::Changes);
pub const DELETING_FILE: Doing = Doing::new("Deleting", "Deleted").dims(Dims::Changes);
pub const RESTORING_FILE: Doing =
    Doing::new("Getting the older version", "Got the older version").dims(Dims::Changes);
pub const SETTING_ASIDE: Doing = Doing::new("Setting changes aside", "Changes set aside")
    .on("stash-main")
    .dims(Dims::Changes);
pub const BRINGING_BACK: Doing = Doing::new("Bringing changes back", "Changes are back")
    .on("pop")
    .dims(Dims::Changes);
pub const DELETING_STASH: Doing = Doing::new("Deleting set-aside changes", "Deleted");
pub const OPENING_TOOL: Doing = Doing::new("Opening the diff tool", "Diff tool closed");

// History
pub const UNDOING: Doing = Doing::new("Undoing", "Undone").on("undo").dims(Dims::All);
pub const REDOING: Doing = Doing::new("Redoing", "Redone").on("redo").dims(Dims::All);
pub const RESETTING: Doing = Doing::new("Moving the branch", "Branch moved").dims(Dims::All);
pub const REVERTING: Doing = Doing::new("Reverting", "Reverted").dims(Dims::All);
pub const COPYING_COMMITS: Doing = Doing::new("Copying commits", "Commits copied").dims(Dims::All);
pub const REWORDING: Doing = Doing::new("Saving the message", "Message saved").dims(Dims::All);
pub const DROPPING: Doing = Doing::new("Removing the commit", "Commit removed").dims(Dims::All);
pub const REWRITING: Doing = Doing::new("Rewriting commits", "Commits rewritten").dims(Dims::All);
pub const SAVING_PATCH: Doing = Doing::new("Saving the patch", "Patch saved");
pub const APPLYING_PATCH: Doing =
    Doing::new("Applying the patch", "Patch applied").dims(Dims::Changes);
pub const CONTINUING: Doing = Doing::new("Continuing", "Continued").dims(Dims::All);
pub const SKIPPING: Doing = Doing::new("Skipping this commit", "Skipped").dims(Dims::All);
pub const ABORTING: Doing = Doing::new("Going back to before", "Back to before").dims(Dims::All);
pub const PUTTING_BACK: Doing = Doing::new("Putting it back", "Put back").dims(Dims::All);
pub const CLEARING_BACKUPS: Doing = Doing::new("Clearing backups", "Backups cleared");
pub const MARKING: Doing =
    Doing::new("Finding the next commit to try", "Ready to try").dims(Dims::All);
pub const ENDING_SEARCH: Doing = Doing::new("Ending the search", "Search ended").dims(Dims::All);
pub const RESOLVING: Doing = Doing::new("Saving the resolution", "Resolved");
pub const REOPENING: Doing = Doing::new("Reopening the conflict", "Conflict reopened");

// Folders beside this one, and settings
pub const ADDING_FOLDER: Doing = Doing::new("Making the worktree", "Worktree made");
pub const REMOVING_FOLDER: Doing = Doing::new("Removing the worktree", "Worktree removed");
pub const UPDATING_FOLDER: Doing = Doing::new("Updating worktrees", "Worktrees updated");
pub const OPENING_VIEW: Doing = Doing::new("Making the folder view", "Folder view made");
pub const WRITING_BACK: Doing = Doing::new("Writing the folder view back", "Written back");
pub const SPLITTING: Doing = Doing::new("Splitting out the folder", "Folder split out");
pub const CLEARING_VIEWS: Doing = Doing::new("Clearing folder views", "Folder views cleared");
pub const CHOOSING_FOLDERS: Doing =
    Doing::new("Changing which folders are here", "Folders changed").dims(Dims::Changes);
pub const SAVING_SETTING: Doing = Doing::new("Saving", "Saved");
pub const CLEANING_LFS: Doing = Doing::new("Removing old LFS files", "Old LFS files removed");
pub const UPDATING_LFS: Doing = Doing::new("Updating LFS", "LFS updated");

// Every repository of a workspace
pub const FETCHING_ALL: Doing = Doing::new("Fetching every repository of", "Fetched");
pub const PULLING_ALL: Doing = Doing::new("Pulling every repository of", "Pulled");

// The server
pub const SENDING: Doing = Doing::new("Sending", "Sent");
pub const CREATING_ISSUE: Doing = Doing::new("Creating the issue", "Issue created");
pub const OPENING_REQUESTS: Doing = Doing::new("Opening change requests", "Change requests opened");
pub const SIGNING_IN: Doing = Doing::new("Signing in to", "Signed in to");
pub const FORGETTING_LOGIN: Doing = Doing::new("Forgetting the login", "Login forgotten");
pub const CHECKING_KEY: Doing = Doing::new("Trying the API key", "API key kept");
pub const REMOVING_KEY: Doing = Doing::new("Removing the API key", "API key removed");
pub const UPDATING_APP: Doing = Doing::new("Updating to", "Updated to");
pub const INSTALLING_JOSH: Doing = Doing::new("Installing josh", "Installed josh");
pub const RUNNING_COMMAND: Doing = Doing::new("Running", "Finished");
pub const READING_CHANGES: Doing =
    Doing::new("Reading your changes", "Changes read").on("ai-split");
pub const ASKING_AI: Doing = Doing::new("Asking the AI", "Answered");
