//! The words of the later features: folder views, updates, accounts, the timeline, AI and the rest.

use super::*;

// Folder views with josh

pub const JOSH_OPEN_FOLDER: &str = "Open folder as its own repo";
pub const JOSH_SPLIT_FOLDER: &str = "Split folder into a new repo…";
pub const JOSH_COMBINED: &str = "Open several folders as one repo…";
pub const JOSH_INSTALL: &str = "Install folder views";
pub const JOSH_SHA1_ONLY: &str = "Folder views work only in SHA-1 repositories.";
pub const JOSH_NEEDED: &str =
    "Folder views are not installed. Install them in Settings, Repository.";
pub const JOSH_OPENING: &str = "Making the folder view…";
pub const JOSH_SECTION: &str = "Folder views";
pub const JOSH_PROGRAM: &str = "Folder view program";
pub const JOSH_VIEWS_NONE: &str = "No folder views of this repository yet.";
pub const JOSH_OPEN: &str = "Open";
pub const JOSH_CLEAR: &str = "Clear folder views";
pub const JOSH_CLEAR_TITLE: &str = "Clear folder views?";
pub const JOSH_CLEAR_BODY: &str = "Removes the folder views of this repository and the data kept for them, with any commits made in a view that were not written back. Branches, tags and files are not touched.";
pub const JOSH_CLEARED: &str = "Folder views cleared.";
pub const JOSH_FOLDERS: &str = "Folders, separated by commas (e.g. frontend, backend/api)";
pub const JOSH_SPLIT_TITLE: &str = "Split folder into a new repo";
pub const JOSH_SPLIT_FOLDER_FIELD: &str = "Folder";
pub const JOSH_SPLIT_DEST: &str = "New repository folder (must be empty or not exist)";
pub const JOSH_SPLIT_OK: &str = "Split";
pub const JOSH_SPLIT_DONE: &str = "Split into a new repository at";
pub const JOSH_COMBINED_TITLE: &str = "Open several folders as one repo";
pub const JOSH_NO_BRANCH: &str = "Switch to a branch first: a folder view follows a branch.";
pub const JOSH_BAD_FOLDER: &str = "That folder can't be used for a view:";
pub const JOSH_UNSUPPORTED: &str =
    "A folder view can't use a folder with this name (use letters, digits, '.', '_', '-' and '/'):";
pub const JOSH_VIEW_OF: &str = "Folder view of";
pub const JOSH_UPDATE: &str = "Update from repo";
pub const JOSH_WRITE_BACK: &str = "Write back";
pub const JOSH_WRITTEN: &str = "Written back to the repository. Commits:";
pub const JOSH_NOTHING: &str = "Nothing to write back: the view has no new commits.";
pub const JOSH_UPDATED: &str = "The view was updated from the repository.";
pub const JOSH_CURRENT: &str = "The view is up to date.";
pub const JOSH_DIVERGED: &str = "Both the view and the repository have new commits in these folders: put the view's commits on top of the repository's ";

// Updates

pub const CMD_UPDATES: &str = "Updates";
pub const UPD_TITLE: &str = "Updates";
pub const UPD_BADGE_TIP: &str = "An update is waiting";
pub const UPD_BANNER_READY: &str = "is ready to install";
pub const UPD_BANNER_NOW: &str = "Update now";
pub const UPD_BANNER_LATER: &str = "Later";
pub const UPD_CHECK_NOW: &str = "Check now";
pub const UPD_CHECKING: &str = "Checking…";
pub const UPD_NEVER: &str = "Not checked yet. Check now to look for new versions.";
pub const UPD_NOTE: &str = "Nothing is installed until you confirm.";
pub const UPD_PROGRAM: &str = "Program";
pub const UPD_INSTALLED: &str = "Installed";
pub const UPD_LATEST: &str = "Latest";
pub const UPD_NOT_INSTALLED: &str = "Not installed";
pub const UPD_UNKNOWN: &str = "Unknown";
pub const UPD_UP_TO_DATE: &str = "Up to date";
pub const UPD_UPDATE: &str = "Update";
pub const UPD_INSTALL: &str = "Install";
pub const UPD_RUN: &str = "Check and update";
pub const UPD_GH_MISSING: &str = "Git-eze updates itself without gh. The other programs need the GitHub CLI: install it from cli.github.com, then press Check now.";
pub const UPD_GH_SIGNED_OUT: &str = "Sign in to GitHub to look for updates to the other programs.";
pub const UPD_CLAUDE: &str = "Claude Code";
pub const UPD_HOW_TO_INSTALL: &str = "How to install";
pub const UPD_SIGN_IN: &str = "Sign in";
pub const UPD_NO_RELEASE: &str = "No release has been published yet.";
pub const UPD_SELF_TITLE: &str = "Update Git-eze?";
pub const UPD_SELF_BODY: &str = "Downloads the release from GitHub, checks its SHA-256, replaces this program and restarts Git-eze. Open windows are closed and reopened from the session. Version:";
pub const UPD_SELF_BODY_MSI: &str = "Downloads the installer from GitHub, checks its SHA-256, then closes Git-eze and runs the installer (msiexec, with a progress bar). Open Git-eze again when it finishes; your windows come back from the session. Version:";
pub const UPD_SELF_OK: &str = "Update and restart";
pub const UPD_JOSH_TITLE: &str = "Install josh?";
pub const UPD_JOSH_BODY: &str = "Downloads josh from github.com/josh-project/josh releases through gh, checks its SHA-256 and puts it in Git-eze's tools folder. Version:";
pub const UPD_JOSH_DONE: &str = "josh is installed:";
pub const UPD_JOSH_NO_ASSET: &str =
    "josh publishes no download for this computer. See its install guide:";
pub const UPD_CMD_TITLE: &str = "Run this update command?";
pub const UPD_CMD_BODY: &str = "Git-eze will run exactly this command:";
pub const UPD_CMD_SHOW: &str = "Run this in a terminal (it needs administrator rights):";
pub const UPD_CMD_DONE: &str = "The update command finished:";
pub const UPD_WORKING: &str = "Working…";
pub const UPD_FAILED: &str = "The update did not happen:";
pub const SET_UPDATE_CHECK: &str = "Check for updates daily";

// Accounts per repository
pub const CMD_SWITCH_ACCOUNT: &str = "Switch GitHub account";
pub const ACCT_SWITCH_PLACEHOLDER: &str = "GitHub account for this repository...";
pub const ACCT_CURRENT: &str = "(this repository)";
pub const ACCT_FOLLOW_NOT_THERE: &str = "is not signed in to your terminals' gh, so they were left as they are. To let them follow, run in a terminal:";
pub const SET_TERMINALS_FOLLOW: &str = "Terminals follow the tab's account";
pub const ACCT_GITHUB: &str = "GitHub account";
pub const ACCT_DEFAULT: &str = "Your default account";
pub const ACCT_YOUR_GH: &str = "(your gh)";
// The undo timeline (N1a).
pub const CMD_TOGGLE_TIMELINE: &str = "Show or hide the undo timeline";
pub const TB_TIMELINE: &str = "Timeline";
pub const TL_TITLE: &str = "Undo timeline: everything that happened here, newest first";
pub const TL_EMPTY: &str = "Nothing has happened in this repository yet.";
pub const TL_PUT_BACK: &str = "Put it back";
pub const TL_PUT_BACK_TIP: &str = "Return to how things were before this, after you confirm";
pub const TL_PUT_BACK_TITLE: &str = "Put this back?";
pub const TL_DESC_RESET: &str = "The current branch moves back to this commit. Uncommitted changes are kept; git stops rather than overwrite them. A backup of where it is now is kept for 30 days.";
pub const TL_DESC_BRANCH: &str = "The branch is made again:";
pub const TL_DESC_STASH: &str = "The changes go back on the set-aside list.";
pub const TL_DESC_FILE: &str = "The file goes back to how it was before you discarded it.";
pub const TL_SRC_REFLOG: &str = "git";
pub const TL_SRC_STASH: &str = "set aside";
pub const TL_SRC_APP: &str = "app";
pub const TL_SRC_BACKUP: &str = "backup";
pub const SET_BACKUPS: &str = "Backups";
pub const SETH_BACKUPS: &str = "Before a reset, a rewrite (rebase), a branch delete, deleting set-aside changes or a force push, the app saves where things were, hidden from the branch list, for 30 days. They are listed in the timeline.";
pub const SETK_BACKUPS: &str = "backup refs safety undo timeline clear";
pub const BACKUPS_CLEAR: &str = "Clear backups";
pub const BACKUPS_CLEAR_TITLE: &str = "Clear this repository's backups?";
pub const BACKUPS_CLEAR_BODY: &str = "Every backup the app saved in this repository is removed. What they kept can then only be found in git's own record (reflog), until git clears it.";
pub const BACKUPS_CLEARED: &str = "backup(s) cleared";

// The preview before a risky action (N1b).
pub const PV_SAFE: &str = "Nothing is lost, and no file conflicts.";
pub const PV_LOST: &str = "These commits will no longer be on any branch, remote branch or tag:";
pub const PV_LOST_REMOTE: &str =
    "These commits on the remote will be replaced and leave its branch:";
pub const PV_COMING_IN: &str = "These commits come in:";
pub const PV_COPIED: &str = "This commit is copied:";
pub const PV_REPLAYED: &str = "These commits are replayed onto the new base:";
pub const PV_CONFLICT: &str = "These files will conflict:";
pub const PV_MAY_CONFLICT: &str = "These files may conflict while replaying:";
pub const PV_STOPS_AT: &str = "Editing will pause at commit";
pub const PV_MORE: &str = "more";
pub const PV_REMOTE_MOVED: &str = "Warning: the remote branch has changed since your last fetch. Someone else may have pushed; fetch and look before you overwrite it.";
pub const PV_FAILED: &str = "Could not work out what this would do:";
pub const MERGE_TITLE: &str = "Merge?";
pub const MERGE_OK: &str = "Merge";
pub const REBASE_ASK_TITLE: &str = "Put your commits on top (rebase)?";
pub const REBASE_OK: &str = "Put on top";
pub const RESET_TITLE: &str = "Reset?";
pub const RESET_OK: &str = "Reset";

pub const ACCT_ADD: &str = "Add account…";
pub const ACCT_ONE_PER_HOST: &str =
    "(off: glab keeps one sign-in per server in your system keyring, and this server has one)";
pub const ACCT_GIT_SIGNIN: &str = "Saved login";
pub const ACCT_GIT_NONE: &str = "(the credential helper's usual login)";
pub const ACCT_GIT_SSH: &str = "This repository signs in with SSH keys";
pub const ACCT_GIT_TITLE: &str = "Choose the saved login for this repository";
pub const ACCT_GIT_FIELD: &str = "User name of the saved login (blank: the usual one)";
pub const ACCT_GIT_PATH_FIELD: &str =
    "Tell logins apart by repository path on this host (yes / no)";
pub const ACCT_GIT_OK: &str = "Save to this repository";
pub const ACCT_IDENTITY: &str = "Name and email for commits";
pub const ACCT_IDENTITY_GLOBAL: &str = "Your usual name and email";
pub const ACCT_IDENTITY_TITLE: &str = "Commit identity for this repository";
pub const ACCT_NAME_FIELD: &str = "Name (blank: global)";
pub const ACCT_EMAIL_FIELD: &str = "Email (blank: global)";
pub const ACCT_CLEAR: &str = "Back to the usual sign-in";
pub const ACCT_CLEAR_TITLE: &str = "Remove this repository's own sign-in settings?";
pub const ACCT_CLEAR_BODY: &str = "Forgets the account and commit name chosen for this repository, and uses your usual GitHub account again. Nothing is signed out.";
pub const YES: &str = "yes";

// Settings: Accounts.
pub const ACCTS_HEADING: &str = "Accounts";
pub const ACCTS_NONE: &str = "No GitHub account is signed in.";
pub const ACCTS_EXPIRED: &str = "Sign-in expired";
pub const ACCTS_SIGN_OUT: &str = "Sign out";
pub const ACCTS_SIGN_OUT_TITLE: &str = "Sign out of GitHub?";
pub const ACCTS_SIGN_OUT_BODY: &str = "This computer forgets this account's sign-in. Sign out";
pub const ACCTS_SIGNED_OUT: &str = "Signed out.";
pub const ACCTS_USED_BY: &str = "Used by";
pub const ACCTS_UNUSED: &str = "Not used by a repo yet";
pub const ACCTS_USE_HERE: &str = "Use here";
pub const ACCTS_ADD_ACCOUNT: &str = "Add account";
// Toolbar: the short label under each icon (the tooltip carries the long name).
pub const TB_OPEN: &str = "Open";
pub const TB_OPEN_MENU: &str = "Open or clone…";
pub const TB_LOG: &str = "Log";
pub const TB_UPDATES: &str = "Updates";
pub const COL_GRAPH_COMPACT: &str = "Graph (drag to widen)";
pub const TOOLBAR_OPTIONS: &str = "More options…";
pub const PULL_TIP: &str = "Pull: get the server's new commits and add them to your branch";
pub const PULL_OPTIONS: &str = "Pull options…";
pub const PUSH_OPTIONS: &str = "Push options…";
pub const STASH_OPTIONS: &str = "More ways to set changes aside…";

// Zoom
pub const ZOOM_PILL_TIP: &str = "Zoom (Ctrl+0 resets)";

// The first-launch welcome and the empty window
pub const WELCOME_OF: &str = "of";
pub const WELCOME_NEXT: &str = "Next";
pub const WELCOME_BACK: &str = "Back";
pub const WELCOME_SKIP: &str = "Skip";
pub const WELCOME_FINISH: &str = "Finish";
pub const WELCOME_OPEN_TITLE: &str = "Open a repository";
pub const WELCOME_OPEN_BODY: &str =
    "Open a folder on this computer, or copy a repository from a server.";
pub const WELCOME_OPEN_FOLDER: &str = "Open folder…";
pub const WELCOME_CLONE: &str = "Clone…";
pub const WELCOME_OPENED: &str = "Opened";
pub const WELCOME_SIGNIN_TITLE: &str = "Sign in to GitHub";
pub const WELCOME_SIGNIN_BODY: &str = "Signing in lets you push, and see pull requests and checks.";
pub const WELCOME_SIGNIN: &str = "Sign in";
pub const WELCOME_GH_MISSING: &str =
    "Signing in needs the GitHub app for the terminal, which is not installed yet.";
pub const WELCOME_INSTALL_GH: &str = "Install it";
pub const WELCOME_THEME_TITLE: &str = "Pick a theme";
pub const WELCOME_THEME_BODY: &str = "You can change it any time in Settings.";
pub const WELCOME_GIT_MISSING: &str = "Git-eze needs Git, and it is not installed.";
pub const WELCOME_INSTALL_GIT: &str = "Install Git";
pub const WELCOME_RUN_IN_TERMINAL: &str = "Run this in a terminal:";
pub const WELCOME_INSTALLING: &str = "Installing…";
pub const WELCOME_INSTALLED: &str = "Installed. Restart Git-eze to use it.";
pub const CMD_SHOW_WELCOME: &str = "Show welcome again";
pub const KEY_ENTER: &str = "Enter";
pub const KEY_ESCAPE: &str = "Esc";

// Sign in to GitHub
pub const SI_TITLE: &str = "Sign in to GitHub";
pub const SI_WAY_TOKEN: &str = "Paste a token";
pub const SI_WAY_BROWSER: &str = "Sign in with the browser";
pub const SI_NEXT: &str = "Next";
pub const SI_BACK: &str = "Back";
pub const SI_DONE: &str = "Done";
pub const SI_TOKEN_LINE: &str = "Create a token on GitHub, then paste it here.";
pub const SI_OPEN_GITHUB: &str = "Open GitHub";
pub const SI_OPEN_TOKEN_PAGE: &str = "Open the token page";
pub const SI_NEEDS: &str = "This repo needs:";
/// The same line with no repository open: the token is for GitHub in general.
pub const SI_NEEDS_NO_REPO: &str = "The token allows:";
pub const SI_READ_WRITE: &str = "read and write";
pub const SI_READ: &str = "read-only";
pub const SI_NOTHING: &str = "nothing yet";
pub const SI_CHANGE: &str = "Change…";
pub const SI_TOKEN: &str = "Token";
pub const SI_PERMS_TITLE: &str = "What should this token allow?";
pub const SI_CODE: &str = "Enter this code on GitHub:";
pub const SI_COPY_CODE: &str = "Copy code";
pub const SI_CODE_COPIED: &str = "Code copied.";
pub const SI_STARTING: &str = "Starting…";
pub const SI_WAITING: &str = "Waiting for the browser…";
pub const SI_SIGNED_IN_AS: &str = "Signed in as";
pub const SI_PUSHES_USE: &str = "Pushes from this repo now use";
pub const SI_NEED_GH: &str = "GitHub sign-in needs the gh tool.";
pub const SI_INSTALL: &str = "Install";
pub const SI_CHECK_AGAIN: &str = "Check again";
pub const SI_CHECKING: &str = "Checking…";
pub const SI_INSTALL_STARTED: &str =
    "The installer is running in a terminal. When it finishes, press Check again.";
pub const SI_INSTALL_COPIED: &str =
    "Install command copied. Run it in a terminal, then press Check again.";
pub const SI_PROBLEM_PLAIN: &str =
    "The token is saved in a plain file, not your system's password store.";
pub const SI_PROBLEM_OTHER: &str = "GitHub is signed in as a different account.";
pub const SI_PROBLEM_NONE: &str = "The sign-in did not work.";
pub const SI_TOKEN_REFUSED: &str =
    "GitHub did not accept this token. Check that it was copied whole and has not expired.";
pub const SI_PROBLEM_ENV: &str = "A token set outside Git-eze is used instead:";
pub const SI_FIX_AGAIN: &str = "Sign in again";
pub const SI_USE: &str = "Use";
pub const SI_HERE: &str = "here";
pub const SI_HELPER_NOT_SET: &str = "Pushes from this repo could not be set to use this account.";
pub const SI_DETAILS: &str = "Details";
pub const SI_DETAIL_FOLDER: &str = "Account folder:";
pub const SI_DETAIL_STORE: &str = "Token kept in:";
pub const SI_DETAIL_INSTALL: &str = "Install command:";
pub const CMD_SIGN_IN: &str = "Sign in to GitHub…";
pub const TOK_COPY_LINK: &str = "Copy link";
pub const TOK_LINK_COPIED: &str = "Link copied.";
pub const TOK_PRESET_READ: &str = "Read only";
pub const TOK_PRESET_RW: &str = "Read and write";
pub const TOK_COPY_PERMS: &str = "Copy permissions";
pub const TOK_PERMS_COPIED: &str = "Permissions copied.";
pub const TOK_CHECKS_NOTE: &str = "Fine-grained tokens cannot read check runs made by other apps; workflow runs and commit statuses still show.";
pub const TOK_FEATURE_BROWSE: &str = "Browse, fetch and pull";
pub const TOK_FEATURE_PUSH: &str = "Push";
pub const TOK_FEATURE_VIEW_PRS: &str = "View pull requests";
pub const TOK_FEATURE_WRITE_PRS: &str = "Create, comment on, review or merge pull requests";
pub const TOK_FEATURE_READ_ISSUES: &str = "View issues";
pub const TOK_FEATURE_WRITE_ISSUES: &str = "Create or comment on issues";
pub const TOK_FEATURE_CHECKS: &str = "Actions and status checks";
pub const TOK_FEATURE_UPDATES: &str = "Releases and app updates";
pub const TOK_PASTE_HINT: &str = "Paste the token here";
pub const TOK_SIGN_IN: &str = "Sign in";
pub const TOK_SIGNING_IN: &str = "Signing in…";
pub const TOK_EMPTY: &str = "Paste a token first.";
pub const TOK_STORE_KEYRING: &str = "the system credential store";
pub const TOK_REFUSED_READ_ONLY: &str = "This account can only read.";
pub const TOK_REFUSED_NEEDS: &str = "needs";
pub const TOK_REFUSED_PUSH: &str = "Pushing";
pub const TOK_REFUSED_PR: &str = "Changing pull requests";
pub const TOK_REFUSED_ISSUE: &str = "Changing issues";
pub const TOK_REFUSED_OTHER: &str = "GitHub refused this change for want of a token permission.";
pub const TOK_REFUSED_FIX: &str =
    "Sign in again with a token that has that permission (Sign in to GitHub, Change…), made here:";

// Plain sentences for git failures the app recognises (`git::problem`, S4b). git's own text stays
// in the command log.
pub const ERR_NO_REMOTE: &str =
    "This repository isn't connected to a server yet. Publish it first.";
pub const ERR_BEHIND: &str =
    "The branch on the server has changes you don't have yet. Pull first, then push again.";
pub const ERR_STALE_LEASE: &str = "The branch on the server changed since you last fetched. Fetch, look at what changed, then try again.";
pub const ERR_SIGN_IN: &str = "The server didn't accept your sign-in. Sign in again, then retry.";
pub const ERR_SSH_KEY: &str =
    "The server didn't accept your SSH key. Check that the key is added to your account.";
pub const ERR_NOT_FOUND: &str =
    "The repository wasn't found on the server. Check its address and that you can see it.";
pub const ERR_OFFLINE: &str = "Couldn't reach the server. Check your internet connection.";
pub const ERR_REMOTE_EXISTS: &str = "This repository already has a remote with that name.";
pub const ERR_NO_COMMITS: &str = "There's nothing to push yet. Make a commit first.";
pub const ERR_LOCAL_CHANGES: &str = "Your uncommitted changes would be overwritten. Commit them, or set them aside with Stash, first.";
pub const ERR_LOCKED: &str =
    "Another git program is working in this repository. Wait for it to finish, then try again.";

// Publish this repository (push with no remote, S4b).
pub const PUB_TITLE: &str = "Publish this repository";
pub const PUB_LINE: &str = "Put this repository on a server so you can push to it.";
pub const PUB_WAY_GITHUB: &str = "Create it on GitHub";
pub const PUB_WAY_URL: &str = "Use an existing remote address";
pub const PUB_NAME: &str = "Name";
pub const PUB_PRIVATE: &str = "Private (only you and people you invite can see it)";
pub const PUB_URL: &str = "Remote address";
pub const PUB_URL_HINT: &str = "https://github.com/you/project.git";
pub const PUB_PUBLISH: &str = "Publish";
pub const PUB_WORKING: &str = "Publishing…";
pub const PUB_NEED_NAME: &str = "Type a name using letters, digits, dashes or dots.";
pub const PUB_NEED_URL: &str = "Type the remote's address.";
pub const PUB_NAME_TAKEN: &str =
    "You already have a repository with that name on GitHub. Pick another name.";
pub const PUB_DONE: &str = "Published. Pushes from this branch now go to";

/// The object format as shown on the repository settings page: "SHA-1", "SHA-256", or git's
/// name for a format this build does not know, with a note that it is untested.
pub fn object_format(f: &crate::git::ObjectFormat) -> String {
    use crate::git::ObjectFormat;
    if f.is_untested() {
        return format!(
            "{} ({}-digit ids, {RS_FORMAT_UNTESTED})",
            f.name(),
            f.hex_len()
        );
    }
    match f {
        ObjectFormat::Sha256 => "SHA-256".into(),
        _ => "SHA-1".into(),
    }
}

// Invisible and unusual characters (N2k)

pub const SET_UNUSUAL: &str = "Show invisible and unusual characters";
pub const SETH_UNUSUAL: &str =
    "Zero-width and odd spaces, direction controls and look-alike letters show as small boxes";
pub const SETK_UNUSUAL: &str =
    "invisible whitespace unicode zero width nbsp bom bidi control confusable homoglyph";
pub const UNUSUAL_LOOKS_LIKE: &str = "looks like";

/// What a conflict card says about its two sides' layout (N2k).
pub fn unusual_layout(l: crate::app::unusual::Layout) -> &'static str {
    use crate::app::unusual::Layout::*;
    match l {
        MixedEndings => "Line endings are mixed (Windows and Unix) in this conflict.",
        EndingsDiffer => "The two versions use different line endings (Windows and Unix).",
        MixedIndent => "Tabs and spaces are mixed in the indentation here.",
        IndentDiffers => "One version indents with tabs, the other with spaces.",
    }
}

/// The short label drawn in an unusual character's box.
pub fn unusual_label(kind: crate::app::unusual::Kind, ch: char) -> String {
    use crate::app::unusual::Kind::*;
    match kind {
        ZeroWidthSpace => "ZWSP".into(),
        ZeroWidthNonJoiner => "ZWNJ".into(),
        ZeroWidthJoiner => "ZWJ".into(),
        WordJoiner => "WJ".into(),
        ByteOrderMark => "BOM".into(),
        NoBreakSpace => "NBSP".into(),
        SoftHyphen => "SHY".into(),
        Confusable => ch.to_string(),
        OtherSpace | Bidi | Control => crate::app::unusual::code_point(ch),
    }
}

/// The tooltip of an unusual character: its name and code point.
pub fn unusual_name(kind: crate::app::unusual::Kind, ch: char) -> String {
    use crate::app::unusual::Kind::*;
    let name = match kind {
        ZeroWidthSpace => "Zero-width space",
        ZeroWidthNonJoiner => "Zero-width non-joiner",
        ZeroWidthJoiner => "Zero-width joiner",
        WordJoiner => "Word joiner",
        ByteOrderMark => "Byte order mark",
        NoBreakSpace => "No-break space",
        OtherSpace => "Unicode space",
        Bidi => "Text direction control",
        Control => "Control character",
        SoftHyphen => "Soft hyphen",
        Confusable => "Look-alike letter",
    };
    let code = crate::app::unusual::code_point(ch);
    match crate::app::unusual::confusable(ch).filter(|_| kind == Confusable) {
        Some(a) => format!("{name} ({code}), {UNUSUAL_LOOKS_LIKE} \"{a}\""),
        None => format!("{name} ({code})"),
    }
}

// Editing a file in place (N2l)

pub const EDIT_FILE: &str = "Edit file";
pub const EDIT_FILE_TIP: &str = "Edit this file";
pub const OPEN_IN_EDITOR: &str = "Open in external editor";
pub const EDIT_SAVE_TIP: &str = "Save (Ctrl+S)";
pub const EDIT_BACK_TIP: &str = "Back to the diff";
pub const EDIT_UNSAVED: &str = "Unsaved";
pub const EDIT_SAVING: &str = "Saving…";
pub const CMD_EDIT_FILE: &str = "Edit the open file";
pub const CMD_SAVE_FILE: &str = "Save the edited file";
pub const CMD_BACK_TO_DIFF: &str = "Back to the diff";
pub const CMD_OPEN_IN_EDITOR: &str = "Open the file in an external editor";
pub const EDIT_LEAVE_TITLE: &str = "Save your changes?";
pub const EDIT_DISCARD: &str = "Discard";
pub const EDIT_CHANGED_TITLE: &str = "The file changed on disk";
pub const EDIT_OVERWRITE: &str = "Overwrite";
pub const EDIT_RELOAD: &str = "Reload";
pub const EDIT_RELOAD_TITLE: &str = "Reload and lose your edits?";
pub const EDIT_OUTSIDE: &str = "Only files inside the working folder can be edited.";
pub const EDIT_GIT_DIR: &str = "Git's own files can't be edited here.";
pub const EDIT_MISSING: &str =
    "This file isn't in the working folder, so there is nothing to edit.";
pub const EDIT_TOO_LARGE: &str = "This file is too large to edit here (over 2 MB).";
pub const EDIT_BINARY: &str = "This is a binary file, so it can't be edited here.";
pub const EDIT_NOT_UTF8: &str = "This file isn't UTF-8 text, so it can't be edited here.";
pub const EDIT_READ_FAILED: &str = "Couldn't read the file";
pub const EDIT_SAVE_FAILED: &str = "Couldn't save the file";
pub const EDIT_OPEN_FAILED: &str = "Couldn't open the file in another program";

/// The leave prompt's line: which file has changes not saved.
pub fn edit_leave_body(path: &str) -> String {
    format!("{path} has changes that aren't saved.")
}

pub fn edit_changed_body(path: &str) -> String {
    format!(
        "{path} was changed by another program since you opened it. Overwrite it with your version, reload the version on disk, or cancel and keep editing."
    )
}

pub fn edit_reload_body(path: &str) -> String {
    format!("Your unsaved edits to {path} will be thrown away and the version on disk shown.")
}

/// The one plain line for a file the editor will not open.
pub fn edit_refusal(r: &crate::app::file_edit::Refusal) -> String {
    use crate::app::file_edit::Refusal::*;
    match r {
        Outside => EDIT_OUTSIDE.into(),
        GitDir => EDIT_GIT_DIR.into(),
        Missing => EDIT_MISSING.into(),
        TooLarge => EDIT_TOO_LARGE.into(),
        Binary => EDIT_BINARY.into(),
        NotUtf8 => EDIT_NOT_UTF8.into(),
        Io(e) => format!("{EDIT_READ_FAILED}: {e}"),
    }
}

/// A file's kind in plain words ("PNG image", "ZIP archive").
pub fn fp_kind(kind: crate::app::file_preview::Kind) -> String {
    use crate::app::file_preview::Kind::*;
    match kind {
        Image(_) => format!("{} image", kind.name().to_uppercase()),
        Zip => "ZIP archive".into(),
        Tar => "TAR archive".into(),
        TarGz => "Compressed TAR archive".into(),
        Gzip => "Gzip file".into(),
        Pdf => "PDF document".into(),
        Mp4 => "MP4 video".into(),
        Matroska => "Matroska/WebM video".into(),
        LfsPointer => FP_LFS.into(),
        Executable => "Program or library".into(),
        Text => "Text".into(),
        Binary => "Binary file".into(),
    }
}

/// "12 files" in an archive, "20000+ files" when the list stopped early.
pub fn fp_files(n: usize, cut_short: bool) -> String {
    let plus = if cut_short { "+" } else { "" };
    if n == 1 && !cut_short {
        "1 file".into()
    } else {
        format!("{n}{plus} files")
    }
}

/// "12 pages" in a PDF.
pub fn fp_pages(n: u64) -> String {
    if n == 1 {
        "1 page".into()
    } else {
        format!("{n} pages")
    }
}

/// Why an archive's list could not be read.
pub fn fp_archive_error(e: crate::app::file_preview::archive::ArchiveError) -> &'static str {
    use crate::app::file_preview::archive::ArchiveError::*;
    match e {
        Truncated => "its file list is cut short",
        Damaged => "its file list can't be read",
    }
}

/// The line under a long archive list.
pub fn fp_more_entries(more: usize) -> String {
    if more > 0 {
        format!("and {more} more")
    } else {
        "The list stopped early: the archive is very large.".into()
    }
}

// AI assistance (plan `ai-assist`). Simple by default: one button where it is needed, a short
// preview before anything is sent, and the machinery only under More options.
pub const AI_MESSAGE: &str = "Write with AI";
pub const AI_MESSAGE_TIP: &str = "Suggests a message from your staged changes, using your own Claude Code. You edit it before committing.";
pub const AI_WRITING: &str = "Writing a message…";
pub const AI_PREVIEW_TITLE: &str = "Send to Claude?";
pub const AI_SEND: &str = "Send";
/// The one-time notice (D1), shown above the file list the first time.
pub const AI_NOTICE: &str = "Your staged changes go to Claude using your own Claude Code sign-in. Nothing is sent unless you ask.";
pub const AI_WILL_SEND: &str = "Sends";
pub const AI_HELD_BACK: &str = "Held back";
pub const AI_REASON_SECRET: &str = "looks like a secret";
pub const AI_REASON_IGNORED: &str = "ignored";
pub const AI_REASON_BINARY: &str = "binary";
pub const AI_REASON_LFS: &str = "large file storage";
pub const AI_REASON_TOO_LARGE: &str = "too large";
pub const AI_SUMMARY_ONLY: &str = "summary only";
pub const AI_NOTHING_TO_SEND: &str = "Nothing staged can be sent.";
pub const AI_STAGE_FIRST: &str = "Stage a change first, then AI can describe it";
pub const AI_NOT_INSTALLED: &str = "Claude Code is not installed.";
pub const AI_SIGNED_OUT: &str =
    "Claude Code is not signed in. Run claude auth login in a terminal.";
pub const AI_RATE_LIMITED: &str = "Claude is busy or you reached a limit. Try again later.";
pub const AI_BILLING: &str = "Claude refused because of billing or the cost limit.";
pub const AI_NO_ANSWER: &str = "Claude did not return a usable answer.";
pub const AI_TIMEOUT: &str = "Claude took too long and was stopped.";
pub const AI_COST: &str = "about";
pub const SET_AI: &str = "AI assistance";
pub const SETH_AI: &str = "Uses your own Claude Code, only when you ask.";
pub const SETK_AI: &str = "ai claude commit message suggest anthropic model";
pub const AI_STATUS_SIGNED_IN: &str = "Signed in to Claude as";
pub const AI_STATUS_NOT_FOUND: &str = "Claude Code is not installed.";
pub const AI_STATUS_SIGNED_OUT: &str = "Claude Code is not signed in.";
pub const SET_AI_CONVENTIONAL: &str = "Conventional Commits messages";
pub const SETH_AI_CONVENTIONAL: &str = "Messages like \"feat: add search\".";
pub const SET_AI_PROFILE: &str = "Claude account used by default";
pub const SET_AI_REPO_FOLDER: &str = "Let Claude read a repository's own instructions";
pub const SETH_AI_REPO_FOLDER: &str =
    "Runs in the repository folder, so its own Claude hooks and tools may run.";
pub const SET_AI_ADD: &str = "Another Claude account";
pub const SETH_AI_ADD: &str = "A terminal opens for you to sign in.";
pub const AI_ADD_BTN: &str = "Add account…";
pub const AI_EXISTING_BTN: &str = "Use a folder…";
pub const AI_PICK_FOLDER: &str = "Choose a Claude config folder";
pub const AI_ADDED: &str =
    "Finish signing in in the terminal. The account is ready when it says you are logged in.";
pub const SET_AI_DIY: &str = "Do it yourself";
pub const AI_STEP_CREATE: &str = "Create the account's folder";
pub const AI_STEP_POINT: &str = "Point Claude at it, for this window";
pub const AI_STEP_SIGNIN: &str = "Sign in (use --console for API billing)";
pub const AI_STEP_CHECK: &str = "Check it";
pub const AI_COPY: &str = "Copy";
pub const AI_DOCS: &str = "The same steps are in docs/ai-accounts.md.";
pub const SET_REPO_AI: &str = "AI for this repository";
pub const SETK_REPO_AI: &str = "ai claude off profile account";
pub const AI_REPO_DEFAULT: &str = "Default";
pub const AI_REPO_OFF: &str = "Off";
pub const AI_SUGGEST: &str = "Suggest with AI";
pub const AI_SUGGEST_TIP: &str = "Asks your own Claude Code for a resolution of each conflict. Nothing is saved until you accept.";
pub const AI_SUGGESTING: &str = "Asking Claude…";
pub const AI_SUGGESTED: &str = "Suggested";
pub const AI_LOW_CONFIDENCE: &str = "Claude is unsure: check this one";
pub const AI_ACCEPT: &str = "Accept suggestion";
pub const AI_RESOLVE_ALL: &str = "Resolve all with AI";
pub const AI_RESOLVE_ALL_TITLE: &str = "Save the file with Claude's suggestions?";
pub const AI_RESOLVE_ALL_OK: &str = "Save";
pub const AI_CONFLICT_NOTICE: &str = "This file's conflicts and the lines around them go to Claude using your own Claude Code sign-in. Nothing is sent unless you ask.";
pub const AI_EXPLAIN: &str = "Explain";
pub const AI_EXPLAIN_TIP: &str =
    "Asks your own Claude Code what went wrong. Only the command and git's message are sent.";
pub const AI_EXPLAINING: &str = "Asking Claude…";
pub const AI_EXPLAIN_TITLE: &str = "What went wrong";
pub const AI_ERROR_NOTICE: &str =
    "The failed command and git's message go to Claude using your own Claude Code sign-in.";
pub const AI_COPY_CLOSE: &str = "Copy";
pub const AI_REVIEW: &str = "Review staged changes with AI";
pub const AI_REVIEW_TITLE: &str = "Review";
pub const AI_REVIEWING: &str = "Reviewing…";
pub const AI_NO_FINDINGS: &str = "Claude found nothing to point out.";
pub const AI_EXPLAIN_COMMIT: &str = "Explain this commit with AI";
pub const AI_EXPLAIN_COMMIT_TITLE: &str = "About this commit";
pub const AI_NO_COMMIT: &str = "Select a commit first.";
pub const AI_NOTICE_ANY: &str =
    "This goes to Claude using your own Claude Code sign-in. Nothing is sent unless you ask.";
pub const AI_READING: &str = "Reading…";
pub const AI_NOT_NOW: &str = "Not now";
pub const AI_SHOW_FULL: &str = "Show full text";
pub const AI_HIDE_FULL: &str = "Hide full text";
pub const AI_PR_TIP: &str = "Writes the title and description from this branch's commits and changes, using your own Claude Code. You edit them before creating.";
pub const AI_BRANCH_SUGGEST: &str = "Suggest names";
pub const AI_BRANCH_TIP: &str =
    "Type what the work is about, then ask your own Claude Code for names. Click one to use it.";
pub const AI_BRANCH_SENDS: &str = "what you typed and your branch prefixes";
pub const AI_BRANCH_NEED_TEXT: &str = "Type a few words about the work first.";
pub const AI_BRANCH_NONE: &str = "Claude's names are all taken or not allowed. Try other words.";
pub const AI_STASH_TIP: &str = "Writes a short note from your changes, using your own Claude Code. You edit it before setting them aside.";
pub const AI_NOTHING_CHANGED: &str = "There are no changes that can be sent.";
pub const AI_REBASE_PLAN: &str = "Suggest a plan with AI";
pub const AI_REBASE_TIP: &str = "Asks your own Claude Code how to tidy these commits. Nothing changes until you use the plan and press Start.";
pub const AI_REBASE_SENDS: &str = "the subjects and file counts of these commits";
pub const AI_PLAN_TITLE: &str = "Claude's plan";
pub const AI_PLAN_USE: &str = "Use this plan";
pub const AI_PLAN_DISMISS: &str = "Dismiss";
pub const AI_PLAN_DROP: &str = "suggests dropping this; it is kept for you to decide";
pub const AI_PLAN_CHANGED: &str = "The list no longer matches Claude's plan.";
pub const AI_RELEASE_NOTES: &str = "Write release notes with AI";
pub const AI_RELEASE_TITLE: &str = "Release notes";
pub const AI_RELEASE_NOTICE: &str = "The messages of the commits since the selected commit (or the latest tag) go to Claude using your own Claude Code sign-in. Nothing is sent unless you ask.";
pub const AI_NO_RANGE: &str = "Select the commit the notes start after, or add a tag.";
pub const AI_NO_COMMITS: &str = "There are no commits in that range.";
pub const AI_USE_MESSAGE: &str = "Use this message";
pub const AI_DISCARD: &str = "Discard";
pub const AI_DRAFT_HINT: &str = "Claude's suggestion: use it to put it in the box.";
pub const AI_DISCARD_MESSAGE: &str = "Discard the AI suggestion";

// Drag and drop in the graph (N2b)

pub const DND_TITLE: &str = "What should happen?";
pub const PUSH_SIGNIN_OFFER: &str = "Sign in to GitHub for this repo?";
pub const FORGE_GIT_LOGIN_NEEDED: &str = "This provider needs a saved Git login with API access.";
pub const FORGE_GIT_LOGIN_CHOOSE: &str = "Choose saved Git login";
pub const DND_BODY: &str = "Each choice shows what it would do before it runs.";
pub const DND_NEEDS_BRANCH: &str =
    "Switch to a branch first: a drop changes the branch you are on.";
pub const DND_NOTHING: &str = "Nothing to do there: drop onto a different branch.";
pub const CHERRY_PICK_TITLE: &str = "Copy this commit here (cherry-pick)?";
pub const CHERRY_PICK_OK: &str = "Copy";

pub fn drop_merge(from: &str, into: &str) -> String {
    format!("Merge {from} into {into}")
}

pub fn drop_checkout_merge(from: &str, into: &str) -> String {
    format!("Switch to {into} and merge {from}")
}

pub fn drop_checkout_rebase(branch: &str, onto: &str) -> String {
    format!("Switch to {branch} and put its commits on top of {onto}")
}

pub fn drop_rebase(branch: &str, onto: &str) -> String {
    format!("Put {branch}'s commits on top of {onto} (rebase)")
}

pub fn drop_cherry_pick(branch: &str, onto: &str) -> String {
    format!("Copy {branch}'s last commit onto {onto} (cherry-pick)")
}

pub fn drop_cherry_pick_body(branch: &str) -> String {
    format!("Copy the last commit of {branch} onto the current branch.")
}

// Stacked branches (N2a)

pub const STACK_MARK: &str = "Make a stack ending here";
pub const STACK_REBASE: &str = "Rebuild the whole stack on its base (rebase)";
pub const STACK_PUSH: &str = "Push the whole stack";
pub const STACK_CRS: &str = "Open a pull request per layer";
pub const STACK_FORGET: &str = "Stop treating as a stack";
pub const STACK_NO_BASE: &str = "No main branch found to build a stack on.";
pub const STACK_NOT_A_CHAIN: &str =
    "These branches are not one on top of the other, so they cannot be a stack.";
pub const STACK_REBASE_TITLE: &str = "Rebuild the whole stack?";
pub const STACK_REBASE_OK: &str = "Rebuild";
pub const STACK_PUSH_TITLE: &str = "Push the whole stack?";
pub const STACK_PUSH_OK: &str = "Push";

pub fn stack_marked(branches: &[String]) -> String {
    format!("Stack: {}", branches.join(" → "))
}

pub fn stack_rebase_body(base: &str, branches: &[String]) -> String {
    format!(
        "Replay {} on top of {base}. Each branch is backed up first.",
        branches.join(", ")
    )
}

pub fn stack_push_body(remote: &str, branches: &[String]) -> String {
    format!(
        "Push {} to {remote}, replacing what is there only if nobody else pushed since.",
        branches.join(", ")
    )
}

pub fn stack_opened(made: usize, layers: usize) -> String {
    format!("{made} new pull request(s); {layers} layer(s) in the stack.")
}

// Commit message help (N2g)

pub const CMD_PICK_COMMIT_TYPE: &str = "Choose the commit type";
pub const CMD_INSERT_ISSUE_KEY: &str = "Add the issue key from the branch name";
pub const CMD_USE_TEMPLATE: &str = "Use the commit template";
pub const COMMIT_TYPE_PLACEHOLDER: &str = "Choose a commit type…";
pub const COMMIT_NO_KEY: &str = "This branch's name has no issue key (like ABC-123).";
pub const COMMIT_NO_TEMPLATE: &str = "Git has no commit template set for this repository.";
pub const COMMIT_TEMPLATE_KEPT: &str =
    "The description already has text, so the template was not put in.";

// Saved views (N2f)

pub const VIEWS: &str = "Views";
pub const VIEWS_TIP: &str = "Saved sets of filters for this repository";
pub const VIEW_SAVE: &str = "Save these filters as a view…";
pub const VIEW_SAVE_TITLE: &str = "Save as a view";
pub const VIEW_NAME_FIELD: &str = "Name, like \"my branches\"";
pub const VIEW_NAME_NEEDED: &str = "Type a name to save the view.";
pub const CMD_SWITCH_VIEW: &str = "Switch to a saved view";
pub const CMD_SAVE_VIEW: &str = "Save the filters as a view";
pub const VIEW_PLACEHOLDER: &str = "Choose a saved view…";

pub fn view_saved(name: &str) -> String {
    format!("Saved the view \"{name}\".")
}

pub fn view_delete(name: &str) -> String {
    format!("Delete \"{name}\"")
}

// What happened here? (N2d)

pub const WHY_TITLE: &str = "What happened here?";
pub const CMD_WHAT_HAPPENED: &str = "What happened here?";
pub const WHY_UNCOMMITTED: &str = "This line is not committed yet.";
pub const WHY_NO_CHANGE: &str = "No pull request found for the last change.";
pub const WHY_HISTORY: &str = "Every change to this line, newest first:";
pub const WHY_OPEN_CHANGE: &str = "Open the pull request";

pub fn why_heading(path: &str, line: u32) -> String {
    format!("{path}, line {line}")
}

pub fn why_last(author: &str, when: &str, subject: &str) -> String {
    format!("Last changed by {author}, {when}: {subject}")
}

pub fn why_change(n: u64, title: &str) -> String {
    if title.is_empty() {
        format!("Brought in by pull request #{n}")
    } else {
        format!("Brought in by pull request #{n}: {title}")
    }
}

// Guided bisect (N2h)

pub const BISECT_MARK_BAD: &str = "Bisect: this commit has the problem";
pub const BISECT_MARK_GOOD: &str = "Bisect: this commit is fine";
pub const BISECT_PICK_GOOD: &str =
    "Now right-click a commit without the problem: \"Bisect: this commit is fine\".";
pub const BISECT_PICK_BAD: &str =
    "Now right-click a commit with the problem: \"Bisect: this commit has the problem\".";
pub const CMD_BISECT_GOOD: &str = "Bisect: the commit being tested is fine";
pub const CMD_BISECT_BAD: &str = "Bisect: the commit being tested has the problem";
pub const CMD_BISECT_SKIP: &str = "Bisect: skip the commit being tested";
pub const CMD_BISECT_RUN: &str = "Bisect: let a test command decide";
pub const CMD_BISECT_STOP: &str = "Bisect: stop and go back";
pub const BISECT_GOOD: &str = "Fine";
pub const BISECT_BAD: &str = "Has the problem";
pub const BISECT_SKIP: &str = "Skip";
pub const BISECT_RUN: &str = "Run a test…";
pub const BISECT_STOP: &str = "Stop";
pub const BISECT_STOP_TITLE: &str = "Stop the bisect?";
pub const BISECT_STOP_BODY: &str =
    "The marks so far are dropped and you go back to the branch you started on.";
pub const BISECT_RUN_TITLE: &str = "Let a test command decide";
pub const BISECT_RUN_FIELD: &str =
    "Command: exit 0 when fine, 125 to skip, anything else for the problem";
pub const BISECT_RUNNING: &str = "Bisecting…";
pub const BISECT_BAD_COMMAND: &str = "Type the command to run.";

pub fn bisect_status(remaining: usize, steps: usize, testing: &str) -> String {
    format!("Bisecting: {remaining} commits left, about {steps} more steps. Testing {testing}.")
}

pub fn bisect_found(commit: &str) -> String {
    format!("Found the first commit with the problem: {commit}.")
}

// Review in the app (N3a)
pub const LINE_COMMENTS: &str = "Comments on lines";
pub const LINE_COMMENTS_NONE: &str = "No comments on lines yet.";
pub const OUTDATED: &str = "outdated";
pub const SUGGESTED_CHANGE: &str = "Suggested a change";
pub const CMD_COMMENT_ON_LINE: &str = "Comment on the selected lines";
pub const CMD_SUGGEST_CHANGE: &str = "Suggest a change to the selected lines";
pub const LINE_COMMENT_TITLE: &str = "Comment on these lines";
pub const SUGGEST_TITLE: &str = "Suggest a change";
pub const REPLY_TITLE: &str = "Reply to this comment";
pub const REPLY_TIP: &str = "Reply";
pub const SUGGEST_PLACEHOLDER: &str = "Edit the lines as they should be";
pub const COMMENT_NEEDS_TEXT: &str = "Write the comment first.";
pub const REVIEW_OPEN_FROM_PR: &str =
    "Open a file from the pull request's \"Files changed\" to comment on its lines.";
pub const REVIEW_PICK_NEW_LINE: &str = "Pick a line that is in the new version.";

// Notifications (N3b)
pub const NOTE_APP: &str = "Git-eze";
pub const TB_NOTES: &str = "Alerts";
pub const CMD_NOTICES: &str = "Show notifications";
pub const NOTES_TITLE: &str = "Notifications";
pub const NOTES_NONE: &str =
    "Nothing yet. Review requests, failed checks and merges of your pull requests show here.";
pub const NOTES_CLEAR: &str = "Clear all";
pub const NOTE_REVIEW_REQUESTED: &str = "Review requested";
pub const NOTE_CHECK_FAILED: &str = "A check failed";
pub const NOTE_MERGED: &str = "Merged";
pub const SET_OS_NOTES: &str = "System notifications";
pub const SETH_OS_NOTES: &str =
    "Also show review requests, failed checks and merges outside the app";
pub const SETK_OS_NOTES: &str = "notifications bell alerts toast desktop review checks merged";

// Large repositories (N3c)
pub const CMD_SPARSE: &str = "Choose which folders to have on disk";
pub const CMD_TUNES: &str = "Make git faster in this repository";
pub const SPARSE_TITLE: &str = "Choose which folders to have on disk";
pub const SPARSE_PLACEHOLDER: &str = "One folder per line, for example src/app";
pub const SPARSE_TOPS: &str = "Folders at the top:";
pub const SPARSE_ON: &str = "Only these folders (and the files at the top) are on disk:";
pub const SPARSE_OFF: &str =
    "Every file is on disk. List folders to keep only those (and the files at the top).";
pub const SPARSE_SET: &str = "Keep only these";
pub const SPARSE_ALL: &str = "Have everything";
pub const SPARSE_GO: &str = "Change";
pub const SPARSE_CONFIRM: &str =
    "Files outside these folders leave the work folder; their history stays. Keep only:";
pub const SPARSE_ALL_CONFIRM: &str = "Every file of the repository comes back to disk.";
pub const SPARSE_BAD: &str = "Not a folder of this repository:";
pub const SPARSE_NONE: &str = "List at least one folder.";
pub const SPARSE_DONE: &str = "The folders on disk changed.";
pub const TUNE_TITLE: &str = "Make git faster here";
pub const TUNE_NONE: &str = "Nothing to change: git is already set up well for this repository.";
pub const TUNE_MONITOR: &str = "Watch for file changes";
pub const TUNE_MONITOR_WHY: &str = "git keeps a small helper running that notices changed files, so status no longer reads every folder.";
pub const TUNE_MANY_FILES: &str = "Settings for many files";
pub const TUNE_MANY_FILES_WHY: &str = "A smaller staging file and a cache of untracked files: faster status and commits in big trees.";
pub const TUNE_ON: &str = "Turn on";
pub const TUNE_CONFIRM: &str = "Changes this repository's own git settings only:";
pub const TUNE_DONE: &str = "Turned on for this repository.";
pub const TUNE_NOTICE: &str =
    "This repository is large: \"Make git faster in this repository\" (in the palette) can help.";
pub const CLONE_PARTIAL: &str = "Download file contents only when needed";
pub const CLONE_SPARSE: &str = "Start with only the files at the top (choose folders later)";

// Commit signing (N3d)
pub const CMD_SIGNING: &str = "Set up commit signing";
pub const SIGNING_TITLE: &str = "Sign your commits";
pub const SIGNING_ON: &str =
    "Your commits are signed here. Pick a key to sign with a different one.";
pub const SIGNING_OFF: &str =
    "Signed commits show others they really came from you. Pick the key to sign with:";
pub const SIGNING_NO_KEYS: &str = "No SSH or GPG key found on this computer. Create one (for example with ssh-keygen), then come back.";
pub const SIGNING_EVERYWHERE: &str = "For all my repositories";
pub const SIGNING_GO: &str = "Turn on signing";
pub const SIGNING_CONFIRM: &str = "Sign every new commit with";
pub const SIGNING_HERE: &str = "In this repository only.";
pub const SIGNING_ALL: &str = "In all your repositories.";
pub const SIGNING_DONE: &str = "New commits are signed.";
pub const SIG_VERIFIED: &str = "Signed and verified";
pub const SIG_UNVERIFIED: &str = "Signed, not verified";
pub const SIG_BAD: &str = "Bad signature";
pub const SIG_BY: &str = "by";

// Workspaces (N3e)
pub const CMD_WORKSPACES: &str = "Workspaces…";
pub const CMD_SAVE_WORKSPACE: &str = "Save this window's repositories as a workspace";
pub const WS_TITLE: &str = "Workspaces";
pub const WS_NONE: &str =
    "No workspaces yet. Open the repositories you work on together, then save them as one.";
pub const WS_OPEN: &str = "Open";
pub const WS_STATUS: &str = "Status";
pub const WS_REMOVE: &str = "Remove";
pub const WS_REMOVE_TITLE: &str = "Remove this workspace?";
pub const WS_REMOVE_BODY: &str = "Only the list goes; the repositories stay where they are.";
pub const WS_SAVE: &str = "Save this window's repositories";
pub const WS_SAVE_GO: &str = "Save";
pub const WS_NAME: &str = "Name";
pub const WS_NAME_NEEDED: &str = "Give the workspace a name.";
pub const WS_NOTHING_OPEN: &str = "Open a repository first.";
pub const WS_DETACHED: &str = "no branch";
pub const WS_CLEAN: &str = "nothing changed";
pub const WS_FETCH_ALL: &str = "Fetch all";
pub const WS_FETCHING: &str = "Fetching every repository of the workspace…";

pub fn ws_repos(n: usize) -> String {
    if n == 1 {
        "1 repository".into()
    } else {
        format!("{n} repositories")
    }
}

pub fn ws_changed(n: usize) -> String {
    if n == 1 {
        "1 file changed".into()
    } else {
        format!("{n} files changed")
    }
}

pub fn ws_saved(name: &str) -> String {
    format!("Saved the workspace \"{name}\".")
}

pub fn ws_fetched(ok: usize, failed: usize) -> String {
    if failed == 0 {
        format!("Fetched {}.", ws_repos(ok))
    } else {
        format!("Fetched {}; {failed} could not be fetched.", ws_repos(ok))
    }
}

/// Bitbucket Cloud provider name.
pub const FORGE_BITBUCKET: &str = "Bitbucket";

/// The delete-branch dialog's warning: how many commits only this branch holds.
pub fn del_lost(n: usize) -> String {
    let what = if n == 1 {
        "1 commit is"
    } else {
        &format!("{n} commits are")
    };
    format!("{what} only on this branch and will be lost (a backup is kept for 30 days):")
}

/// The second confirmation before deleting a branch whose commits are merged nowhere.
pub fn force_delete_desc(n: usize) -> String {
    if n == 1 {
        "This branch has 1 commit that is not merged anywhere. Deleting it anyway can lose that commit."
            .to_string()
    } else {
        format!(
            "This branch has {n} commits that are not merged anywhere. Deleting it anyway can lose them."
        )
    }
}
