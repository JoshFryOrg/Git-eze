//! Remotes: adding and removing one, and checking out a branch of one.

pub const ADD_REMOTE_TITLE: &str = "Add a remote";
pub const ADD_REMOTE: &str = "Add";
pub const REMOVE: &str = "Remove";
pub const REMOTE_ADDRESS: &str = "Address (https://… or git@…)";
pub const REMOTE_NAME: &str = "Name";
pub const REMOTE_NEEDS_ADDRESS: &str = "Paste the repository's address first.";
pub const REMOTE_NEEDS_NAME: &str = "Give it a name first.";
pub const REMOTE_UNKNOWN: &str = "There is no remote with that name.";
pub const NO_REMOTES: &str = "This repository has no remotes.";
pub const REMOVE_REMOTE_MENU: &str = "Remove remote…";
pub const REMOVE_REMOTE_TITLE: &str = "Remove remote?";
pub const REMOVE_REMOTE_DESC: &str = "This repository will no longer be connected to";
pub const REMOVE_REMOTE_KEEPS: &str =
    "Nothing on the server is deleted, and your own branches stay.";

pub const REMOTE: &str = "Remote";
pub const CMD_ADD_REMOTE: &str = "Add remote…";

pub const REMOTE_CHECKOUT_TITLE: &str = "Your branch has its own commits";
/// "main has 1 commit that isn't on origin/main." The count's words come from
/// `remote_checkout_desc`.
pub const REMOTE_CHECKOUT_ONE: &str = "commit that isn't on";
pub const REMOTE_CHECKOUT_MANY: &str = "commits that aren't on";
pub const REMOTE_CHECKOUT_THEIRS_ONE: &str = "has 1 commit you don't have.";
pub const REMOTE_CHECKOUT_THEIRS_MANY: &str = "commits you don't have.";
pub const REMOTE_CHECKOUT_RESET_NOTE: &str =
    "Resetting keeps a backup of your commits in the Timeline.";
pub const REMOTE_CHECKOUT_KEEP_A: &str = "Switch to";
pub const REMOTE_CHECKOUT_KEEP_B: &str = "as it is";
pub const REMOTE_CHECKOUT_RESET_A: &str = "Replace with";
pub const REMOTE_CHECKOUT_RESET_B: &str = "to";
