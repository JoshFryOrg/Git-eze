//! What the app says it is doing, and then that it has done it. One line per action, so every
//! action says something of its own (`ui::tab::activity`).

use super::Text;

/// An action's words while it runs and once it is done, and the button that started it (its
/// id), which spins meanwhile. What it acts on ("topic") goes after the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Doing {
    pub now: Text,
    pub done: Text,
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
    const fn new(now: Text, done: Text) -> Self {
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
    pub fn long(label: Text) -> Self {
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
    Doing::new(super::COMMITTING, Text::new("doing-committed"))
        .on("commit")
        .dims(Dims::Changes),
    Doing::new(super::COMMITTING_AND_PUSHING, super::COMMITTED_AND_PUSHED)
        .on("commit")
        .dims(Dims::Changes),
    Doing::new(super::SC_ASKING, Text::new("doing-changes-grouped")).on("ai-split"),
    Doing::new(super::SC_CREATING, Text::new("doing-commits-created"))
        .on("split-create")
        .dims(Dims::All),
    Doing::new(super::MERGING, Text::new("doing-merged")).dims(Dims::All),
    Doing::new(super::REBASING, Text::new("doing-commits-rewritten")).dims(Dims::All),
    Doing::new(super::CATCHING_UP, Text::new("doing-caught-up")).dims(Dims::All),
    Doing::new(super::DELETING_BRANCH, Text::new("doing-branch-deleted")),
    Doing::new(super::CREATING_PR, Text::new("doing-created")),
    Doing::new(super::PUB_WORKING, Text::new("doing-published")),
];

pub const DOING: Doing = Doing::new(super::WORKING, super::DONE);

// Branches and tags
pub const SWITCHING: Doing = Doing::new(
    Text::new("doing-switching-to"),
    Text::new("doing-switched-to"),
)
.dims(Dims::All);
pub const CREATING_BRANCH: Doing = Doing::new(
    Text::new("doing-creating-branch"),
    Text::new("doing-created-branch"),
)
.on("branch");
pub const RENAMING_BRANCH: Doing = Doing::new(
    Text::new("doing-renaming-to"),
    Text::new("doing-renamed-to"),
);
pub const RESETTING_BRANCH: Doing =
    Doing::new(Text::new("doing-replacing"), Text::new("doing-replaced")).dims(Dims::All);
pub const LINKING_BRANCH: Doing = Doing::new(
    Text::new("doing-linking-to-the-server"),
    Text::new("doing-linked-to-the-server"),
);
pub const CREATING_TAG: Doing = Doing::new(
    Text::new("doing-creating-tag"),
    Text::new("doing-created-tag"),
);
pub const DELETING_TAG: Doing = Doing::new(
    Text::new("doing-deleting-tag"),
    Text::new("doing-deleted-tag"),
);
pub const ADDING_REMOTE: Doing = Doing::new(Text::new("doing-adding"), Text::new("doing-added"));
pub const FORKING: Doing = Doing::new(Text::new("doing-forking"), Text::new("doing-forked"));
pub const CHANGING_REMOTE: Doing =
    Doing::new(Text::new("doing-changing"), Text::new("doing-changed"));
pub const REMOVING_REMOTE: Doing =
    Doing::new(Text::new("doing-removing"), Text::new("doing-removed"));
pub const STARTING_RUN: Doing = Doing::new(Text::new("doing-starting"), Text::new("doing-started"));
pub const SAVING_STACK: Doing = Doing::new(
    Text::new("doing-saving-the-stack"),
    Text::new("doing-stack-saved"),
);

// The working tree
pub const STAGING: Doing = Doing::new(Text::new("doing-staging"), Text::new("doing-staged"));
pub const UNSTAGING: Doing = Doing::new(Text::new("doing-unstaging"), Text::new("doing-unstaged"));
pub const DISCARDING: Doing =
    Doing::new(Text::new("doing-discarding"), Text::new("doing-discarded")).dims(Dims::Changes);
pub const APPLYING_LINES: Doing = Doing::new(
    Text::new("doing-applying-the-lines"),
    Text::new("doing-lines-applied"),
);
pub const IGNORING: Doing = Doing::new(
    Text::new("doing-updating-gitignore"),
    Text::new("doing-updated-gitignore"),
)
.dims(Dims::Changes);
pub const DELETING_FILE: Doing =
    Doing::new(Text::new("doing-deleting"), Text::new("doing-deleted")).dims(Dims::Changes);
pub const RESTORING_FILE: Doing = Doing::new(
    Text::new("doing-getting-the-older-version"),
    Text::new("doing-got-the-older-version"),
)
.dims(Dims::Changes);
pub const SETTING_ASIDE: Doing = Doing::new(
    Text::new("doing-setting-changes-aside"),
    Text::new("doing-changes-set-aside"),
)
.on("stash-main")
.dims(Dims::Changes);
pub const BRINGING_BACK: Doing = Doing::new(
    Text::new("doing-bringing-changes-back"),
    Text::new("doing-changes-are-back"),
)
.on("pop")
.dims(Dims::Changes);
pub const DELETING_STASH: Doing = Doing::new(
    Text::new("doing-deleting-set-aside-changes"),
    Text::new("doing-deleted"),
);
pub const OPENING_TOOL: Doing = Doing::new(
    Text::new("doing-opening-the-diff-tool"),
    Text::new("doing-diff-tool-closed"),
);

// History
pub const UNDOING: Doing = Doing::new(Text::new("doing-undoing"), Text::new("doing-undone"))
    .on("undo")
    .dims(Dims::All);
pub const REDOING: Doing = Doing::new(Text::new("doing-redoing"), Text::new("doing-redone"))
    .on("redo")
    .dims(Dims::All);
pub const RESETTING: Doing = Doing::new(
    Text::new("doing-moving-the-branch"),
    Text::new("doing-branch-moved"),
)
.dims(Dims::All);
pub const REVERTING: Doing =
    Doing::new(Text::new("doing-reverting"), Text::new("doing-reverted")).dims(Dims::All);
pub const COPYING_COMMITS: Doing = Doing::new(
    Text::new("doing-copying-commits"),
    Text::new("doing-commits-copied"),
)
.dims(Dims::All);
pub const REWORDING: Doing = Doing::new(
    Text::new("doing-saving-the-message"),
    Text::new("doing-message-saved"),
)
.dims(Dims::All);
pub const DROPPING: Doing = Doing::new(
    Text::new("doing-removing-the-commit"),
    Text::new("doing-commit-removed"),
)
.dims(Dims::All);
pub const REWRITING: Doing = Doing::new(
    Text::new("doing-rewriting-commits"),
    Text::new("doing-commits-rewritten"),
)
.dims(Dims::All);
pub const SAVING_PATCH: Doing = Doing::new(
    Text::new("doing-saving-the-patch"),
    Text::new("doing-patch-saved"),
);
pub const APPLYING_PATCH: Doing = Doing::new(
    Text::new("doing-applying-the-patch"),
    Text::new("doing-patch-applied"),
)
.dims(Dims::Changes);
pub const CONTINUING: Doing =
    Doing::new(Text::new("doing-continuing"), Text::new("doing-continued")).dims(Dims::All);
pub const SKIPPING: Doing = Doing::new(
    Text::new("doing-skipping-this-commit"),
    Text::new("doing-skipped"),
)
.dims(Dims::All);
pub const ABORTING: Doing = Doing::new(
    Text::new("doing-going-back-to-before"),
    Text::new("doing-back-to-before"),
)
.dims(Dims::All);
pub const PUTTING_BACK: Doing = Doing::new(
    Text::new("doing-putting-it-back"),
    Text::new("doing-put-back"),
)
.dims(Dims::All);
pub const CLEARING_BACKUPS: Doing = Doing::new(
    Text::new("doing-clearing-backups"),
    Text::new("doing-backups-cleared"),
);
pub const MARKING: Doing = Doing::new(
    Text::new("doing-finding-the-next-commit-to-try"),
    Text::new("doing-ready-to-try"),
)
.dims(Dims::All);
pub const ENDING_SEARCH: Doing = Doing::new(
    Text::new("doing-ending-the-search"),
    Text::new("doing-search-ended"),
)
.dims(Dims::All);
pub const RESOLVING: Doing = Doing::new(
    Text::new("doing-saving-the-resolution"),
    Text::new("doing-resolved"),
);
pub const REOPENING: Doing = Doing::new(
    Text::new("doing-reopening-the-conflict"),
    Text::new("doing-conflict-reopened"),
);

// Folders beside this one, and settings
pub const ADDING_FOLDER: Doing = Doing::new(
    Text::new("doing-making-the-worktree"),
    Text::new("doing-worktree-made"),
);
pub const REMOVING_FOLDER: Doing = Doing::new(
    Text::new("doing-removing-the-worktree"),
    Text::new("doing-worktree-removed"),
);
pub const UPDATING_FOLDER: Doing = Doing::new(
    Text::new("doing-updating-worktrees"),
    Text::new("doing-worktrees-updated"),
);
pub const OPENING_VIEW: Doing = Doing::new(
    Text::new("doing-making-the-folder-view"),
    Text::new("doing-folder-view-made"),
);
pub const WRITING_BACK: Doing = Doing::new(
    Text::new("doing-writing-the-folder-view-back"),
    Text::new("doing-written-back"),
);
pub const SPLITTING: Doing = Doing::new(
    Text::new("doing-splitting-out-the-folder"),
    Text::new("doing-folder-split-out"),
);
pub const CLEARING_VIEWS: Doing = Doing::new(
    Text::new("doing-clearing-folder-views"),
    Text::new("doing-folder-views-cleared"),
);
pub const CHOOSING_FOLDERS: Doing = Doing::new(
    Text::new("doing-changing-which-folders-are-here"),
    Text::new("doing-folders-changed"),
)
.dims(Dims::Changes);
pub const SAVING_SETTING: Doing = Doing::new(Text::new("doing-saving"), Text::new("doing-saved"));
pub const CLEANING_LFS: Doing = Doing::new(
    Text::new("doing-removing-old-lfs-files"),
    Text::new("doing-old-lfs-files-removed"),
);
pub const UPDATING_LFS: Doing = Doing::new(
    Text::new("doing-updating-lfs"),
    Text::new("doing-lfs-updated"),
);

// Every repository of a workspace
pub const FETCHING_ALL: Doing = Doing::new(
    Text::new("doing-fetching-every-repository-of"),
    Text::new("doing-fetched"),
);
pub const PULLING_ALL: Doing = Doing::new(
    Text::new("doing-pulling-every-repository-of"),
    Text::new("doing-pulled"),
);

// The server
pub const SENDING: Doing = Doing::new(Text::new("doing-sending"), Text::new("doing-sent"));
pub const CREATING_ISSUE: Doing = Doing::new(
    Text::new("doing-creating-the-issue"),
    Text::new("doing-issue-created"),
);
pub const OPENING_REQUESTS: Doing = Doing::new(
    Text::new("doing-opening-change-requests"),
    Text::new("doing-change-requests-opened"),
);
pub const SIGNING_IN: Doing = Doing::new(
    Text::new("doing-signing-in-to"),
    Text::new("doing-signed-in-to"),
);
pub const FORGETTING_LOGIN: Doing = Doing::new(
    Text::new("doing-forgetting-the-login"),
    Text::new("doing-login-forgotten"),
);
pub const CHECKING_KEY: Doing = Doing::new(
    Text::new("doing-trying-the-api-key"),
    Text::new("doing-api-key-kept"),
);
pub const REMOVING_KEY: Doing = Doing::new(
    Text::new("doing-removing-the-api-key"),
    Text::new("doing-api-key-removed"),
);
pub const UPDATING_APP: Doing = Doing::new(
    Text::new("doing-updating-to"),
    Text::new("doing-updated-to"),
);
pub const INSTALLING_JOSH: Doing = Doing::new(
    Text::new("doing-installing-josh"),
    Text::new("doing-installed-josh"),
);
pub const RUNNING_COMMAND: Doing =
    Doing::new(Text::new("doing-running"), Text::new("doing-finished"));
pub const READING_CHANGES: Doing = Doing::new(
    Text::new("doing-reading-your-changes"),
    Text::new("doing-changes-read"),
)
.on("ai-split");
pub const ASKING_AI: Doing = Doing::new(
    Text::new("doing-asking-the-ai"),
    Text::new("doing-answered"),
);
