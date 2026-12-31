//! The words of the later features: folder views, updates, accounts, the timeline, AI and the rest.

use crate::msg;

use super::*;

// Folder views with josh

pub const JOSH_OPEN_FOLDER: Text = Text::new("josh-open-folder");
pub const JOSH_SPLIT_FOLDER: Text = Text::new("josh-split-folder");
pub const JOSH_COMBINED: Text = Text::new("josh-combined");
pub const JOSH_INSTALL: Text = Text::new("josh-install");
pub const JOSH_SHA1_ONLY: Text = Text::new("josh-sha1-only");
pub const JOSH_NEEDED: Text = Text::new("josh-needed");
pub const JOSH_SECTION: Text = Text::new("josh-section");
pub const JOSH_PROGRAM: Text = Text::new("josh-program");
pub const JOSH_VIEWS_NONE: Text = Text::new("josh-views-none");
pub const JOSH_OPEN: Text = Text::new("josh-open");
pub const JOSH_CLEAR: Text = Text::new("josh-clear");
pub const JOSH_CLEAR_TITLE: Text = Text::new("josh-clear-title");
pub const JOSH_CLEAR_BODY: Text = Text::new("josh-clear-body");
pub const JOSH_CLEARED: Text = Text::new("josh-cleared");
pub const JOSH_FOLDERS: Text = Text::new("josh-folders");
pub const JOSH_SPLIT_TITLE: Text = Text::new("josh-split-title");
pub const JOSH_SPLIT_FOLDER_FIELD: Text = Text::new("josh-split-folder-field");
pub const JOSH_SPLIT_DEST: Text = Text::new("josh-split-dest");
pub const JOSH_SPLIT_OK: Text = Text::new("josh-split-ok");
pub const JOSH_COMBINED_TITLE: Text = Text::new("josh-combined-title");
pub const JOSH_NO_BRANCH: Text = Text::new("josh-no-branch");
pub const JOSH_UPDATE: Text = Text::new("josh-update");
pub const JOSH_NOTHING: Text = Text::new("josh-nothing");
pub const JOSH_UPDATED: Text = Text::new("josh-updated");
pub const JOSH_CURRENT: Text = Text::new("josh-current");

// Updates

pub const CMD_UPDATES: Text = Text::new("cmd-updates");
pub const UPD_TITLE: Text = Text::new("upd-title");
pub const UPD_BADGE_TIP: Text = Text::new("upd-badge-tip");
pub const UPD_BANNER_NOW: Text = Text::new("upd-banner-now");
pub const UPD_BANNER_LATER: Text = Text::new("upd-banner-later");
pub const UPD_CHECK_NOW: Text = Text::new("upd-check-now");
pub const UPD_CHECKING: Text = Text::new("upd-checking");
pub const UPD_NEVER: Text = Text::new("upd-never");
pub const UPD_NOTE: Text = Text::new("upd-note");
pub const UPD_PROGRAM: Text = Text::new("upd-program");
pub const UPD_INSTALLED: Text = Text::new("upd-installed");
pub const UPD_LATEST: Text = Text::new("upd-latest");
pub const UPD_NOT_INSTALLED: Text = Text::new("upd-not-installed");
pub const UPD_UNKNOWN: Text = Text::new("upd-unknown");
pub const UPD_UP_TO_DATE: Text = Text::new("upd-up-to-date");
pub const UPD_UPDATE: Text = Text::new("upd-update");
pub const UPD_INSTALL: Text = Text::new("upd-install");
pub const UPD_RUN: Text = Text::new("upd-run");
pub const UPD_GH_MISSING: Text = Text::new("upd-gh-missing");
pub const UPD_GH_SIGNED_OUT: Text = Text::new("upd-gh-signed-out");
pub const UPD_CLAUDE: Text = Text::new("upd-claude");
pub const UPD_CODEX: Text = Text::new("upd-codex");
pub const UPD_FOR_APP: Text = Text::new("upd-for-app");
pub const UPD_FOR_GIT: Text = Text::new("upd-for-git");
pub const UPD_FOR_GH: Text = Text::new("upd-for-gh");
pub const UPD_FOR_JOSH: Text = Text::new("upd-for-josh");
pub const UPD_FOR_CLAUDE: Text = Text::new("upd-for-claude");
pub const UPD_FOR_CODEX: Text = Text::new("upd-for-codex");
pub const UPD_WHATS_NEW: Text = Text::new("upd-whats-new");
pub const UPD_NOTES_HIDE: Text = Text::new("upd-notes-hide");
pub const UPD_NOTES_READING: Text = Text::new("upd-notes-reading");
pub const UPD_NOTES_NONE: Text = Text::new("upd-notes-none");
pub const UPD_NOTES_ALL: Text = Text::new("upd-notes-all");
pub const UPD_HOW_TO_INSTALL: Text = Text::new("upd-how-to-install");
pub const UPD_SIGN_IN: Text = Text::new("upd-sign-in");
pub const UPD_NO_RELEASE: Text = Text::new("upd-no-release");
pub const UPD_SELF_TITLE: Text = Text::new("upd-self-title");
pub const UPD_SELF_BODY: Text = Text::new("upd-self-body");
pub const UPD_SELF_BODY_MSI: Text = Text::new("upd-self-body-msi");
pub const UPD_SELF_OK: Text = Text::new("upd-self-ok");
pub const UPD_JOSH_TITLE: Text = Text::new("upd-josh-title");
pub const UPD_CMD_TITLE: Text = Text::new("upd-cmd-title");
pub const SET_UPDATE_CHECK: Text = Text::new("set-update-check");

// Accounts per repository
pub const CMD_SWITCH_ACCOUNT: Text = Text::new("cmd-switch-account");
pub const ACCT_SWITCH_PLACEHOLDER: Text = Text::new("acct-switch-placeholder");
pub const SET_TERMINALS_FOLLOW: Text = Text::new("set-terminals-follow");
pub const ACCT_GITHUB: Text = Text::new("acct-github");
pub const ACCT_DEFAULT: Text = Text::new("acct-default");
// The undo timeline (N1a).
pub const CMD_TOGGLE_TIMELINE: Text = Text::new("cmd-toggle-timeline");
pub const TB_TIMELINE: Text = Text::new("tb-timeline");
pub const TL_TITLE: Text = Text::new("tl-title");
pub const TL_EMPTY: Text = Text::new("tl-empty");
pub const TL_PUT_BACK: Text = Text::new("tl-put-back");
pub const TL_PUT_BACK_TIP: Text = Text::new("tl-put-back-tip");
pub const TL_PUT_BACK_TITLE: Text = Text::new("tl-put-back-title");
pub const TL_DESC_STASH: Text = Text::new("tl-desc-stash");
pub const TL_DESC_FILE: Text = Text::new("tl-desc-file");
pub const TL_SRC_REFLOG: Text = Text::new("tl-src-reflog");
pub const TL_SRC_STASH: Text = Text::new("tl-src-stash");
pub const TL_SRC_APP: Text = Text::new("tl-src-app");
pub const TL_SRC_BACKUP: Text = Text::new("tl-src-backup");
pub const SET_BACKUPS: Text = Text::new("set-backups");
pub const SETH_BACKUPS: Text = Text::new("seth-backups");
pub const SETK_BACKUPS: Text = Text::new("setk-backups");
pub const BACKUPS_CLEAR: Text = Text::new("backups-clear");
pub const BACKUPS_CLEAR_TITLE: Text = Text::new("backups-clear-title");
pub const BACKUPS_CLEAR_BODY: Text = Text::new("backups-clear-body");

// The preview before a risky action (N1b).
pub const PV_SAFE: Text = Text::new("pv-safe");
pub const PV_LOST: Text = Text::new("pv-lost");
pub const PV_LOST_REMOTE: Text = Text::new("pv-lost-remote");
pub const PV_COMING_IN: Text = Text::new("pv-coming-in");
pub const PV_COPIED: Text = Text::new("pv-copied");
pub const PV_REPLAYED: Text = Text::new("pv-replayed");
pub const PV_CONFLICT: Text = Text::new("pv-conflict");
pub const PV_MAY_CONFLICT: Text = Text::new("pv-may-conflict");
pub const PV_STOPS_AT: Text = Text::new("pv-stops-at");
pub const PV_REMOTE_MOVED: Text = Text::new("pv-remote-moved");
pub const MERGE_TITLE: Text = Text::new("merge-title");
pub const MERGE_OK: Text = Text::new("merge-ok");
pub const REBASE_ASK_TITLE: Text = Text::new("rebase-ask-title");
pub const REBASE_OK: Text = Text::new("rebase-ok");
pub const RESET_TITLE: Text = Text::new("reset-title");
pub const RESET_OK: Text = Text::new("reset-ok");

pub const ACCT_ADD: Text = Text::new("acct-add");
pub const ACCT_GIT_SIGNIN: Text = Text::new("acct-git-signin");
pub const ACCT_GIT_NONE: Text = Text::new("acct-git-none");
pub const ACCT_GIT_SSH: Text = Text::new("acct-git-ssh");
pub const ACCT_GIT_TITLE: Text = Text::new("acct-git-title");
pub const ACCT_GIT_FIELD: Text = Text::new("acct-git-field");
pub const ACCT_GIT_PATH_FIELD: Text = Text::new("acct-git-path-field");
pub const ACCT_GIT_OK: Text = Text::new("acct-git-ok");
pub const ACCT_IDENTITY: Text = Text::new("acct-identity");
pub const ACCT_IDENTITY_GLOBAL: Text = Text::new("acct-identity-global");
pub const ACCT_IDENTITY_TITLE: Text = Text::new("acct-identity-title");
pub const ACCT_NAME_FIELD: Text = Text::new("acct-name-field");
pub const ACCT_EMAIL_FIELD: Text = Text::new("acct-email-field");
pub const ACCT_CLEAR: Text = Text::new("acct-clear");
pub const ACCT_CLEAR_TITLE: Text = Text::new("acct-clear-title");
pub const ACCT_CLEAR_BODY: Text = Text::new("acct-clear-body");
pub const YES: Text = Text::new("yes");

// Settings: Accounts.
pub const ACCTS_HEADING: Text = Text::new("accts-heading");
pub const ACCTS_NONE: Text = Text::new("accts-none");
pub const ACCTS_EXPIRED: Text = Text::new("accts-expired");
pub const ACCTS_SIGN_OUT: Text = Text::new("accts-sign-out");
pub const ACCTS_SIGN_OUT_TITLE: Text = Text::new("accts-sign-out-title");
pub const ACCTS_SIGNED_OUT: Text = Text::new("accts-signed-out");
pub const ACCTS_UNUSED: Text = Text::new("accts-unused");
pub const ACCTS_DEFAULT: Text = Text::new("accts-default");
pub const ACCTS_HOW: Text = Text::new("accts-how");
pub const ACCTS_HOW_GIT: Text = Text::new("accts-how-git");
pub const ACCTS_HOW_FORGE: Text = Text::new("accts-how-forge");
pub const ACCTS_HOW_KEPT: Text = Text::new("accts-how-kept");
pub const ACCTS_GIT_MANAGER: Text = Text::new("accts-git-manager");
pub const ACCTS_GIT_KEYCHAIN: Text = Text::new("accts-git-keychain");
pub const ACCTS_GIT_OTHER: Text = Text::new("accts-git-other");
pub const ACCTS_GIT_NONE: Text = Text::new("accts-git-none");
pub const ACCTS_FORGE_NONE: Text = Text::new("accts-forge-none");
pub const ACCTS_USE_HERE: Text = Text::new("accts-use-here");
pub const ACCTS_ADD_ACCOUNT: Text = Text::new("accts-add-account");
// Toolbar: the short label under each icon (the tooltip carries the long name).
pub const TB_OPEN: Text = Text::new("tb-open");
pub const TB_OPEN_MENU: Text = Text::new("tb-open-menu");
pub const TB_LOG: Text = Text::new("tb-log");
pub const TB_UPDATES: Text = Text::new("tb-updates");
pub const COL_GRAPH_COMPACT: Text = Text::new("col-graph-compact");
pub const TOOLBAR_OPTIONS: Text = Text::new("toolbar-options");
pub const PULL_TIP: Text = Text::new("pull-tip");
pub const PULL_OPTIONS: Text = Text::new("pull-options");
pub const PUSH_OPTIONS: Text = Text::new("push-options");
pub const STASH_OPTIONS: Text = Text::new("stash-options");

// Zoom
pub const ZOOM_PILL_TIP: Text = Text::new("zoom-pill-tip");

// The first-launch welcome and the empty window
pub const WELCOME_NEXT: Text = Text::new("welcome-next");
pub const WELCOME_BACK: Text = Text::new("welcome-back");
pub const WELCOME_SKIP: Text = Text::new("welcome-skip");
pub const WELCOME_FINISH: Text = Text::new("welcome-finish");
pub const WELCOME_OPEN_TITLE: Text = Text::new("welcome-open-title");
pub const WELCOME_OPEN_BODY: Text = Text::new("welcome-open-body");
pub const WELCOME_OPEN_FOLDER: Text = Text::new("welcome-open-folder");
pub const WELCOME_CLONE: Text = Text::new("welcome-clone");
pub const WELCOME_SIGNIN_TITLE: Text = Text::new("welcome-signin-title");
pub const WELCOME_SIGNIN_BODY: Text = Text::new("welcome-signin-body");
pub const WELCOME_SIGNIN: Text = Text::new("welcome-signin");
pub const WELCOME_GH_MISSING: Text = Text::new("welcome-gh-missing");
pub const WELCOME_INSTALL_GH: Text = Text::new("welcome-install-gh");
pub const WELCOME_THEME_TITLE: Text = Text::new("welcome-theme-title");
pub const WELCOME_THEME_BODY: Text = Text::new("welcome-theme-body");
pub const WELCOME_GIT_MISSING: Text = Text::new("welcome-git-missing");
pub const WELCOME_INSTALL_GIT: Text = Text::new("welcome-install-git");
pub const WELCOME_RUN_IN_TERMINAL: Text = Text::new("welcome-run-in-terminal");
pub const WELCOME_INSTALLING: Text = Text::new("welcome-installing");
pub const WELCOME_INSTALLED: Text = Text::new("welcome-installed");
pub const CMD_SHOW_WELCOME: Text = Text::new("cmd-show-welcome");
pub const KEY_ENTER: Text = Text::new("key-enter");
pub const KEY_ESCAPE: Text = Text::new("key-escape");

// Sign in to GitHub
pub const SI_TITLE: Text = Text::new("si-title");
pub const SI_WAY_TOKEN: Text = Text::new("si-way-token");
pub const SI_WAY_BROWSER: Text = Text::new("si-way-browser");
pub const SI_NEXT: Text = Text::new("si-next");
pub const SI_BACK: Text = Text::new("si-back");
pub const SI_DONE: Text = Text::new("si-done");
pub const SI_TOKEN_LINE: Text = Text::new("si-token-line");
pub const SI_OPEN_GITHUB: Text = Text::new("si-open-github");
pub const SI_OPEN_TOKEN_PAGE: Text = Text::new("si-open-token-page");
pub const SI_NEEDS: Text = Text::new("si-needs");
/// The same line with no repository open: the token is for GitHub in general.
pub const SI_NEEDS_NO_REPO: Text = Text::new("si-needs-no-repo");
pub const SI_READ_WRITE: Text = Text::new("si-read-write");
pub const SI_READ: Text = Text::new("si-read");
pub const SI_NOTHING: Text = Text::new("si-nothing");
pub const SI_CHANGE: Text = Text::new("si-change");
pub const SI_TOKEN: Text = Text::new("si-token");
pub const SI_PERMS_TITLE: Text = Text::new("si-perms-title");
pub const SI_CODE: Text = Text::new("si-code");
pub const SI_COPY_CODE: Text = Text::new("si-copy-code");
pub const SI_CODE_COPIED: Text = Text::new("si-code-copied");
pub const SI_STARTING: Text = Text::new("si-starting");
pub const SI_WAITING: Text = Text::new("si-waiting");
pub const SI_NEED_GH: Text = Text::new("si-need-gh");
pub const SI_INSTALL: Text = Text::new("si-install");
pub const SI_CHECK_AGAIN: Text = Text::new("si-check-again");
pub const SI_CHECKING: Text = Text::new("si-checking");
pub const SI_INSTALL_STARTED: Text = Text::new("si-install-started");
pub const SI_INSTALL_COPIED: Text = Text::new("si-install-copied");
pub const SI_PROBLEM_PLAIN: Text = Text::new("si-problem-plain");
pub const SI_PROBLEM_OTHER: Text = Text::new("si-problem-other");
pub const SI_PROBLEM_NONE: Text = Text::new("si-problem-none");
pub const SI_TOKEN_REFUSED: Text = Text::new("si-token-refused");
pub const SI_FIX_AGAIN: Text = Text::new("si-fix-again");
pub const SI_HELPER_NOT_SET: Text = Text::new("si-helper-not-set");
pub const SI_DETAILS: Text = Text::new("si-details");
pub const CMD_SIGN_IN: Text = Text::new("cmd-sign-in");
pub const TOK_COPY_LINK: Text = Text::new("tok-copy-link");
pub const TOK_LINK_COPIED: Text = Text::new("tok-link-copied");
pub const TOK_PRESET_READ: Text = Text::new("tok-preset-read");
pub const TOK_PRESET_RW: Text = Text::new("tok-preset-rw");
pub const TOK_COPY_PERMS: Text = Text::new("tok-copy-perms");
pub const TOK_PERMS_COPIED: Text = Text::new("tok-perms-copied");
pub const TOK_CHECKS_NOTE: Text = Text::new("tok-checks-note");
pub const TOK_FEATURE_BROWSE: Text = Text::new("tok-feature-browse");
pub const TOK_FEATURE_PUSH: Text = Text::new("tok-feature-push");
pub const TOK_FEATURE_VIEW_PRS: Text = Text::new("tok-feature-view-prs");
pub const TOK_FEATURE_WRITE_PRS: Text = Text::new("tok-feature-write-prs");
pub const TOK_FEATURE_READ_ISSUES: Text = Text::new("tok-feature-read-issues");
pub const TOK_FEATURE_WRITE_ISSUES: Text = Text::new("tok-feature-write-issues");
pub const TOK_FEATURE_CHECKS: Text = Text::new("tok-feature-checks");
pub const TOK_FEATURE_UPDATES: Text = Text::new("tok-feature-updates");
pub const TOK_PASTE_HINT: Text = Text::new("tok-paste-hint");
pub const TOK_SIGN_IN: Text = Text::new("tok-sign-in");
pub const TOK_SIGNING_IN: Text = Text::new("tok-signing-in");
pub const TOK_EMPTY: Text = Text::new("tok-empty");
pub const TOK_STORE_KEYRING: Text = Text::new("tok-store-keyring");
pub const TOK_REFUSED_PUSH: Text = Text::new("tok-refused-push");
pub const TOK_REFUSED_PR: Text = Text::new("tok-refused-pr");
pub const TOK_REFUSED_ISSUE: Text = Text::new("tok-refused-issue");
pub const TOK_REFUSED_OTHER: Text = Text::new("tok-refused-other");

// Plain sentences for git failures the app recognises (`git::problem`, S4b). git's own text stays
// in the command log.
pub const ERR_NO_REMOTE: Text = Text::new("err-no-remote");
pub const ERR_NOT_ON_SERVER: Text = Text::new("err-not-on-server");
pub const ERR_OTHER_NAME: Text = Text::new("err-other-name");

pub const PR_UPDATE_BRANCH: Text = Text::new("pr-update-branch");
pub const PR_UPDATED: Text = Text::new("pr-updated");

// Before a commit (`ui::tab::precommit`).
pub const RISKY_TITLE: Text = Text::new("risky-title");
pub const RISKY_BODY: Text = Text::new("risky-body");
pub const RISKY_IGNORE: Text = Text::new("risky-ignore");
pub const RISKY_ANYWAY: Text = Text::new("risky-anyway");
pub const RISKY_IGNORED_ALL: Text = Text::new("risky-ignored-all");
pub const MAIN_BODY: Text = Text::new("main-commit-body");
pub const MAIN_NEW_BRANCH: Text = Text::new("main-commit-new-branch");
pub const MAIN_DONT_ASK: Text = Text::new("main-commit-dont-ask");
pub const MAIN_BRANCH_TITLE: Text = Text::new("main-commit-branch-title");
pub const MAIN_BRANCH_NAME: Text = Text::new("main-commit-branch-name");
pub const MAIN_BRANCH_OK: Text = Text::new("main-commit-branch-ok");

/// What `git::risky` found about a file, in a few words.
pub fn risk(risk: crate::git::risky::Risk) -> &'static str {
    use crate::git::risky::Risk;
    match risk {
        Risk::Settings => Text::new("risk-settings"),
        Risk::PrivateKey => Text::new("risk-private-key"),
        Risk::KeyStore => Text::new("risk-key-store"),
        Risk::Login => Text::new("risk-login"),
        Risk::CloudKey => Text::new("risk-cloud-key"),
        Risk::TerraformState => Text::new("risk-terraform"),
        Risk::Token => Text::new("risk-token"),
        Risk::Database => Text::new("risk-database"),
        Risk::Dependencies => Text::new("risk-dependencies"),
        Risk::Clutter => Text::new("risk-clutter"),
        Risk::TooLarge => Text::new("risk-too-large"),
    }
    .get()
}

// Tidying up after a merge (`ui::tab::tidy`).
pub const TIDY: Text = Text::new("tidy");
pub const TIDY_NOT_NOW: Text = Text::new("tidy-not-now");
pub const TIDY_TITLE: Text = Text::new("tidy-title");
pub const TIDY_OK: Text = Text::new("tidy-ok");
pub const TIDYING: Text = Text::new("tidying");
pub const TIDY_UNSAVED: Text = Text::new("tidy-stop-unsaved");
pub const TIDY_COMMITS: Text = Text::new("tidy-stop-commits");

/// On a branch, and on Push, when it syncs with `upstream`, whose name is not its own.
pub fn other_name_tip(upstream: &str) -> String {
    crate::msg!("other-name-tip", upstream)
}
pub const ERR_BEHIND: Text = Text::new("err-behind");
pub const ERR_STALE_LEASE: Text = Text::new("err-stale-lease");
pub const ERR_SIGN_IN: Text = Text::new("err-sign-in");
pub const ERR_SSH_KEY: Text = Text::new("err-ssh-key");
pub const ERR_NOT_FOUND: Text = Text::new("err-not-found");
pub const ERR_OFFLINE: Text = Text::new("err-offline");
pub const ERR_REMOTE_EXISTS: Text = Text::new("err-remote-exists");
pub const ERR_NO_COMMITS: Text = Text::new("err-no-commits");
pub const ERR_LOCAL_CHANGES: Text = Text::new("err-local-changes");
pub const ERR_LOCKED: Text = Text::new("err-locked");

// Publish this repository (push with no remote, S4b).
pub const PUB_TITLE: Text = Text::new("pub-title");
pub const PUB_LINE: Text = Text::new("pub-line");
pub const PUB_WAY_GITHUB: Text = Text::new("pub-way-github");
pub const PUB_WAY_URL: Text = Text::new("pub-way-url");
pub const PUB_NAME: Text = Text::new("pub-name");
pub const PUB_PRIVATE: Text = Text::new("pub-private");
pub const PUB_PRIVATE_ORG: Text = Text::new("pub-private-org");
pub const PUB_OWNER: Text = Text::new("pub-owner");
pub const PUB_OWNERS_READING: Text = Text::new("pub-owners-reading");
pub const PUB_OWNERS_FAILED: Text = Text::new("pub-owners-failed");
pub const PUB_DESCRIPTION: Text = Text::new("pub-description");
pub const PUB_DESCRIPTION_HINT: Text = Text::new("pub-description-hint");
pub const PUB_URL: Text = Text::new("pub-url");
pub const PUB_URL_HINT: Text = Text::new("pub-url-hint");
pub const PUB_PUBLISH: Text = Text::new("pub-publish");
pub const PUB_WORKING: Text = Text::new("pub-working");
pub const PUB_NEED_NAME: Text = Text::new("pub-need-name");
pub const PUB_NEED_URL: Text = Text::new("pub-need-url");
pub const PUB_NAME_TAKEN: Text = Text::new("pub-name-taken");

/// The object format as shown on the repository settings page: "SHA-1", "SHA-256", or git's
/// name for a format this build does not know, with a note that it is untested.
pub fn object_format(f: &crate::git::ObjectFormat) -> String {
    use crate::git::ObjectFormat;
    if f.is_untested() {
        return msg!(
            "object-format-untested",
            name = f.name(),
            digits = f.hex_len()
        );
    }
    match f {
        ObjectFormat::Sha256 => "SHA-256".into(),
        _ => "SHA-1".into(),
    }
}

// Invisible and unusual characters (N2k)

pub const SET_UNUSUAL: Text = Text::new("set-unusual");
pub const SETH_UNUSUAL: Text = Text::new("seth-unusual");
pub const SETK_UNUSUAL: Text = Text::new("setk-unusual");

/// What a conflict card says about its two sides' layout (N2k).
pub fn unusual_layout(l: crate::app::unusual::Layout) -> &'static str {
    use crate::app::unusual::Layout::*;
    match l {
        MixedEndings => Text::new("unusual-layout-line-endings-are").get(),
        EndingsDiffer => Text::new("unusual-layout-the-two-versions").get(),
        MixedIndent => Text::new("unusual-layout-tabs-and-spaces").get(),
        IndentDiffers => Text::new("unusual-layout-one-version-indents").get(),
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
        ZeroWidthSpace => Text::new("unusual-zero-width-space"),
        ZeroWidthNonJoiner => Text::new("unusual-zero-width-non-joiner"),
        ZeroWidthJoiner => Text::new("unusual-zero-width-joiner"),
        WordJoiner => Text::new("unusual-word-joiner"),
        ByteOrderMark => Text::new("unusual-byte-order-mark"),
        NoBreakSpace => Text::new("unusual-no-break-space"),
        OtherSpace => Text::new("unusual-unicode-space"),
        Bidi => Text::new("unusual-text-direction-control"),
        Control => Text::new("unusual-control-character"),
        SoftHyphen => Text::new("unusual-soft-hyphen"),
        Confusable => Text::new("unusual-look-alike-letter"),
    };
    let code = crate::app::unusual::code_point(ch);
    match crate::app::unusual::confusable(ch).filter(|_| kind == Confusable) {
        Some(a) => msg!("unusual-name-like", name, code, like = a.to_string()),
        None => msg!("unusual-name", name, code),
    }
}

// Editing a file in place (N2l)

pub const EDIT_FILE: Text = Text::new("edit-file");
pub const EDIT_FILE_TIP: Text = Text::new("edit-file-tip");
pub const OPEN_IN_EDITOR: Text = Text::new("open-in-editor");
pub const EDIT_SAVE_TIP: Text = Text::new("edit-save-tip");
pub const EDIT_BACK_TIP: Text = Text::new("edit-back-tip");
pub const EDIT_UNSAVED: Text = Text::new("edit-unsaved");
pub const EDIT_SAVING: Text = Text::new("edit-saving");
pub const CMD_EDIT_FILE: Text = Text::new("cmd-edit-file");
pub const CMD_SAVE_FILE: Text = Text::new("cmd-save-file");
pub const CMD_BACK_TO_DIFF: Text = Text::new("cmd-back-to-diff");
pub const CMD_OPEN_IN_EDITOR: Text = Text::new("cmd-open-in-editor");
pub const EDIT_LEAVE_TITLE: Text = Text::new("edit-leave-title");
pub const EDIT_DISCARD: Text = Text::new("edit-discard");
pub const EDIT_CHANGED_TITLE: Text = Text::new("edit-changed-title");
pub const EDIT_OVERWRITE: Text = Text::new("edit-overwrite");
pub const EDIT_RELOAD: Text = Text::new("edit-reload");
pub const EDIT_RELOAD_TITLE: Text = Text::new("edit-reload-title");
pub const EDIT_OUTSIDE: Text = Text::new("edit-outside");
pub const EDIT_GIT_DIR: Text = Text::new("edit-git-dir");
pub const EDIT_MISSING: Text = Text::new("edit-missing");
pub const EDIT_TOO_LARGE: Text = Text::new("edit-too-large");
pub const EDIT_BINARY: Text = Text::new("edit-binary");
pub const EDIT_NOT_UTF8: Text = Text::new("edit-not-utf8");

/// The leave prompt's line: which file has changes not saved.
pub fn edit_leave_body(path: &str) -> String {
    msg!("edit-leave-body", path)
}

pub fn edit_changed_body(path: &str) -> String {
    msg!("edit-changed-body", path)
}

pub fn edit_reload_body(path: &str) -> String {
    msg!("edit-reload-body", path)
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
        Io(e) => msg!("edit-read-failed-why", why = e),
    }
}

/// A file's kind in plain words ("PNG image", "ZIP archive").
pub fn fp_kind(kind: crate::app::file_preview::Kind) -> String {
    use crate::app::file_preview::Kind::*;
    match kind {
        Image(_) => msg!("fp-kind-image", format = kind.name().to_uppercase()),
        Zip => msg!("fp-kind-zip-archive"),
        Tar => msg!("fp-kind-tar-archive"),
        TarGz => msg!("fp-kind-compressed-tar-archive"),
        Gzip => msg!("fp-kind-gzip-file"),
        Pdf => msg!("fp-kind-pdf-document"),
        Font(f) => super::fp_font_kind(f).into(),
        Mp4 => msg!("fp-kind-mp4-video"),
        Matroska => msg!("fp-kind-matroska-webm-video"),
        LfsPointer => FP_LFS.into(),
        Executable => msg!("fp-kind-program-or-library"),
        Text => msg!("fp-kind-text"),
        Binary => msg!("fp-kind-binary-file"),
    }
}

/// "12 files" in an archive, "20000+ files" when the list stopped early.
pub fn fp_files(n: usize, cut_short: bool) -> String {
    match cut_short {
        true => msg!("fp-files-at-least", n),
        false => msg!("fp-files", n),
    }
}

/// "12 pages" in a PDF.
pub fn fp_pages(n: u64) -> String {
    msg!("fp-pages", n)
}

/// Why an archive's list could not be read.
pub fn fp_archive_error(e: crate::app::file_preview::archive::ArchiveError) -> &'static str {
    use crate::app::file_preview::archive::ArchiveError::*;
    match e {
        Truncated => Text::new("fp-archive-error-its-file-list").get(),
        Damaged => Text::new("fp-archive-error-its-file-list-x").get(),
    }
}

/// The line under a long archive list.
pub fn fp_more_entries(more: usize) -> String {
    if more > 0 {
        msg!("fp-more-entries-and-more", more)
    } else {
        msg!("fp-more-entries-the-list-stopped")
    }
}

// AI assistance (plan `ai-assist`). Simple by default: one button where it is needed, a short
// preview before anything is sent, and the machinery only under More options.
pub const AI_MESSAGE: Text = Text::new("ai-message");
pub const AI_WRITING: Text = Text::new("ai-writing");
pub const AI_PREVIEW_TITLE: Text = Text::new("ai-preview-title");
pub const AI_PREVIEW_TITLE_CODEX: Text = Text::new("ai-preview-title-codex");
pub const AI_SEND: Text = Text::new("ai-send");
/// The one-time notice (D1), shown above the file list the first time.
pub const AI_NOTICE: Text = Text::new("ai-notice");
pub const AI_REASON_SECRET: Text = Text::new("ai-reason-secret");
pub const AI_REASON_IGNORED: Text = Text::new("ai-reason-ignored");
pub const AI_REASON_BINARY: Text = Text::new("ai-reason-binary");
pub const AI_REASON_LFS: Text = Text::new("ai-reason-lfs");
pub const AI_REASON_TOO_LARGE: Text = Text::new("ai-reason-too-large");
pub const AI_NOTHING_TO_SEND: Text = Text::new("ai-nothing-to-send");
pub const AI_STAGE_FIRST: Text = Text::new("ai-stage-first");
pub const AI_NO_ANSWER: Text = Text::new("ai-no-answer");
pub const AI_COST: Text = Text::new("ai-cost");
pub const AI_COST_CENT: Text = Text::new("ai-cost-cent");
pub const SET_AI: Text = Text::new("set-ai");
pub const SETH_AI: Text = Text::new("seth-ai");
pub const SETK_AI: Text = Text::new("setk-ai");
pub const SET_AI_CONVENTIONAL: Text = Text::new("set-ai-conventional");
pub const SETH_AI_CONVENTIONAL: Text = Text::new("seth-ai-conventional");
pub const SET_AI_PROFILE: Text = Text::new("set-ai-profile");
pub const SETH_AI_PROFILE: Text = Text::new("seth-ai-profile");
pub const SET_AI_REPO_FOLDER: Text = Text::new("set-ai-repo-folder");
pub const SETH_AI_REPO_FOLDER: Text = Text::new("seth-ai-repo-folder");
pub const SET_AI_ADD: Text = Text::new("set-ai-add");
pub const SETH_AI_ADD: Text = Text::new("seth-ai-add");
pub const AI_ADD_BTN: Text = Text::new("ai-add-btn");
pub const AI_EXISTING_BTN: Text = Text::new("ai-existing-btn");
pub const AI_PICK_FOLDER: Text = Text::new("ai-pick-folder");
pub const AI_ADDED: Text = Text::new("ai-added");
pub const SET_AI_DIY: Text = Text::new("set-ai-diy");
pub const AI_STEP_CREATE: Text = Text::new("ai-step-create");
pub const AI_STEP_POINT: Text = Text::new("ai-step-point");
pub const AI_STEP_SIGNIN: Text = Text::new("ai-step-signin");
pub const AI_STEP_CHECK: Text = Text::new("ai-step-check");
pub const AI_COPY: Text = Text::new("ai-copy");
pub const AI_DOCS: Text = Text::new("ai-docs");
pub const SET_REPO_AI: Text = Text::new("set-repo-ai");
pub const SETK_REPO_AI: Text = Text::new("setk-repo-ai");
pub const AI_REPO_DEFAULT: Text = Text::new("ai-repo-default");
pub const AI_REPO_OFF: Text = Text::new("ai-repo-off");
pub const AI_SUGGEST: Text = Text::new("ai-suggest");
pub const AI_SUGGEST_TIP: Text = Text::new("ai-suggest-tip");
pub const AI_SUGGESTING: Text = Text::new("ai-suggesting");
pub const AI_SUGGESTED: Text = Text::new("ai-suggested");
pub const AI_ACCEPT: Text = Text::new("ai-accept");
pub const AI_RESOLVE_ALL: Text = Text::new("ai-resolve-all");
pub const AI_RESOLVE_ALL_TITLE: Text = Text::new("ai-resolve-all-title");
pub const AI_RESOLVE_ALL_OK: Text = Text::new("ai-resolve-all-ok");
pub const AI_CONFLICT_NOTICE: Text = Text::new("ai-conflict-notice");
pub const AI_EXPLAIN: Text = Text::new("ai-explain");
pub const AI_EXPLAIN_TIP: Text = Text::new("ai-explain-tip");
pub const AI_EXPLAINING: Text = Text::new("ai-explaining");
pub const AI_EXPLAIN_TITLE: Text = Text::new("ai-explain-title");
pub const AI_ERROR_NOTICE: Text = Text::new("ai-error-notice");
pub const AI_COPY_CLOSE: Text = Text::new("ai-copy-close");
pub const AI_REVIEW: Text = Text::new("ai-review");
pub const AI_REVIEW_TITLE: Text = Text::new("ai-review-title");
pub const AI_REVIEWING: Text = Text::new("ai-reviewing");
pub const AI_NO_FINDINGS: Text = Text::new("ai-no-findings");
pub const AI_EXPLAIN_COMMIT: Text = Text::new("ai-explain-commit");
pub const AI_EXPLAIN_COMMIT_TITLE: Text = Text::new("ai-explain-commit-title");
pub const AI_NO_COMMIT: Text = Text::new("ai-no-commit");
pub const AI_NOTICE_ANY: Text = Text::new("ai-notice-any");
pub const AI_READING: Text = Text::new("ai-reading");
pub const AI_NOT_NOW: Text = Text::new("ai-not-now");
pub const AI_SHOW_FULL: Text = Text::new("ai-show-full");
pub const AI_HIDE_FULL: Text = Text::new("ai-hide-full");
pub const AI_PR_TIP: Text = Text::new("ai-pr-tip");
pub const AI_BRANCH_SUGGEST: Text = Text::new("ai-branch-suggest");
pub const AI_BRANCH_TIP: Text = Text::new("ai-branch-tip");
pub const AI_BRANCH_SENDS: Text = Text::new("ai-branch-sends");
pub const AI_BRANCH_NEED_TEXT: Text = Text::new("ai-branch-need-text");
pub const AI_BRANCH_NONE: Text = Text::new("ai-branch-none");
pub const AI_STASH_TIP: Text = Text::new("ai-stash-tip");
pub const AI_NOTHING_CHANGED: Text = Text::new("ai-nothing-changed");
pub const AI_REBASE_PLAN: Text = Text::new("ai-rebase-plan");
pub const AI_REBASE_TIP: Text = Text::new("ai-rebase-tip");
pub const AI_REBASE_SENDS: Text = Text::new("ai-rebase-sends");
pub const AI_PLAN_TITLE: Text = Text::new("ai-plan-title");
pub const AI_PLAN_USE: Text = Text::new("ai-plan-use");
pub const AI_PLAN_DISMISS: Text = Text::new("ai-plan-dismiss");
pub const AI_PLAN_CHANGED: Text = Text::new("ai-plan-changed");
pub const AI_RELEASE_NOTES: Text = Text::new("ai-release-notes");
pub const AI_RELEASE_TITLE: Text = Text::new("ai-release-title");
pub const AI_RELEASE_NOTICE: Text = Text::new("ai-release-notice");
pub const AI_NO_RANGE: Text = Text::new("ai-no-range");
pub const AI_NO_COMMITS: Text = Text::new("ai-no-commits");
pub const AI_USE_MESSAGE: Text = Text::new("ai-use-message");
pub const AI_DISCARD: Text = Text::new("ai-discard");
pub const AI_DRAFT_HINT: Text = Text::new("ai-draft-hint");
pub const AI_DISCARD_MESSAGE: Text = Text::new("ai-discard-message");

// Drag and drop in the graph (N2b)

pub const DND_TITLE: Text = Text::new("dnd-title");
pub const PUSH_SIGNIN_OFFER: Text = Text::new("push-signin-offer");
pub const FORGE_GIT_LOGIN_NEEDED: Text = Text::new("forge-git-login-needed");
pub const FORGE_GIT_LOGIN_CHOOSE: Text = Text::new("forge-git-login-choose");
pub const DND_BODY: Text = Text::new("dnd-body");
pub const DND_NEEDS_BRANCH: Text = Text::new("dnd-needs-branch");
pub const DND_NOTHING: Text = Text::new("dnd-nothing");
pub const CHERRY_PICK_TITLE: Text = Text::new("cherry-pick-title");
pub const CHERRY_PICK_OK: Text = Text::new("cherry-pick-ok");

pub fn drop_merge(from: &str, into: &str) -> String {
    msg!("drop-merge-said", from, into)
}

pub fn drop_checkout_merge(from: &str, into: &str) -> String {
    msg!("drop-checkout-merge", into, from)
}

pub fn drop_checkout_rebase(branch: &str, onto: &str) -> String {
    msg!("drop-checkout-rebase", branch, onto)
}

pub fn drop_rebase(branch: &str, onto: &str) -> String {
    msg!("drop-rebase", branch, onto)
}

pub fn drop_cherry_pick(branch: &str, onto: &str) -> String {
    msg!("drop-cherry-pick", branch, onto)
}

pub fn drop_cherry_pick_body(branch: &str) -> String {
    msg!("drop-cherry-pick-body", branch)
}

// Stacked branches (N2a)

pub const STACK_MARK: Text = Text::new("stack-mark");
pub const STACK_REBASE: Text = Text::new("stack-rebase");
pub const STACK_PUSH: Text = Text::new("stack-push");
pub const STACK_CRS: Text = Text::new("stack-crs");
pub const STACK_FORGET: Text = Text::new("stack-forget");
pub const STACK_NO_BASE: Text = Text::new("stack-no-base");
pub const STACK_NOT_A_CHAIN: Text = Text::new("stack-not-a-chain");
pub const STACK_REBASE_TITLE: Text = Text::new("stack-rebase-title");
pub const STACK_REBASE_OK: Text = Text::new("stack-rebase-ok");
pub const STACK_PUSH_TITLE: Text = Text::new("stack-push-title");
pub const STACK_PUSH_OK: Text = Text::new("stack-push-ok");

pub fn stack_marked(branches: &[String]) -> String {
    msg!("stack-marked", branches = branches.join(" → "))
}

pub fn stack_rebase_body(base: &str, branches: &[String]) -> String {
    msg!("stack-rebase-body", base, branches = branches.join(", "))
}

pub fn stack_push_body(remote: &str, branches: &[String]) -> String {
    msg!("stack-push-body", remote, branches = branches.join(", "))
}

pub fn stack_opened(made: usize, layers: usize) -> String {
    format!(
        "{} {}",
        msg!("stack-opened", made),
        msg!("stack-layers", layers)
    )
}

// Commit message help (N2g)

pub const CMD_PICK_COMMIT_TYPE: Text = Text::new("cmd-pick-commit-type");
pub const CMD_INSERT_ISSUE_KEY: Text = Text::new("cmd-insert-issue-key");
pub const CMD_USE_TEMPLATE: Text = Text::new("cmd-use-template");
pub const COMMIT_TYPE_PLACEHOLDER: Text = Text::new("commit-type-placeholder");
pub const COMMIT_NO_KEY: Text = Text::new("commit-no-key");
pub const COMMIT_NO_TEMPLATE: Text = Text::new("commit-no-template");
pub const COMMIT_TEMPLATE_KEPT: Text = Text::new("commit-template-kept");

// Saved views (N2f)

pub const VIEWS: Text = Text::new("views");
pub const VIEWS_TIP: Text = Text::new("views-tip");
pub const VIEW_SAVE: Text = Text::new("view-save");
pub const VIEW_SAVE_TITLE: Text = Text::new("view-save-title");
pub const VIEW_NAME_FIELD: Text = Text::new("view-name-field");
pub const VIEW_NAME_NEEDED: Text = Text::new("view-name-needed");
pub const CMD_SWITCH_VIEW: Text = Text::new("cmd-switch-view");
pub const CMD_SAVE_VIEW: Text = Text::new("cmd-save-view");
pub const VIEW_PLACEHOLDER: Text = Text::new("view-placeholder");

pub fn view_saved(name: &str) -> String {
    msg!("view-saved", name)
}

pub fn view_delete(name: &str) -> String {
    msg!("view-delete", name)
}

// What happened here? (N2d)

pub const WHY_TITLE: Text = Text::new("why-title");
pub const CMD_WHAT_HAPPENED: Text = Text::new("cmd-what-happened");
pub const WHY_UNCOMMITTED: Text = Text::new("why-uncommitted");
pub const WHY_NO_CHANGE: Text = Text::new("why-no-change");
pub const WHY_HISTORY: Text = Text::new("why-history");
pub const WHY_OPEN_CHANGE: Text = Text::new("why-open-change");

pub fn why_heading(path: &str, line: u32) -> String {
    msg!("why-heading", path, line)
}

pub fn why_last(author: &str, when: &str, subject: &str) -> String {
    msg!("why-last", author, when, subject)
}

pub fn why_change(n: u64, title: &str) -> String {
    match title.is_empty() {
        true => msg!("why-change", n),
        false => msg!("why-change-title", n, title),
    }
}

// Guided bisect (N2h)

pub const BISECT_MARK_BAD: Text = Text::new("bisect-mark-bad");
pub const BISECT_MARK_GOOD: Text = Text::new("bisect-mark-good");
pub const BISECT_PICK_GOOD: Text = Text::new("bisect-pick-good");
pub const BISECT_PICK_BAD: Text = Text::new("bisect-pick-bad");
pub const CMD_BISECT_GOOD: Text = Text::new("cmd-bisect-good");
pub const CMD_BISECT_BAD: Text = Text::new("cmd-bisect-bad");
pub const CMD_BISECT_SKIP: Text = Text::new("cmd-bisect-skip");
pub const CMD_BISECT_RUN: Text = Text::new("cmd-bisect-run");
pub const CMD_BISECT_STOP: Text = Text::new("cmd-bisect-stop");
pub const BISECT_GOOD: Text = Text::new("bisect-good");
pub const BISECT_BAD: Text = Text::new("bisect-bad");
pub const BISECT_SKIP: Text = Text::new("bisect-skip");
pub const BISECT_RUN: Text = Text::new("bisect-run");
pub const BISECT_STOP: Text = Text::new("bisect-stop");
pub const BISECT_STOP_TITLE: Text = Text::new("bisect-stop-title");
pub const BISECT_STOP_BODY: Text = Text::new("bisect-stop-body");
pub const BISECT_RUN_TITLE: Text = Text::new("bisect-run-title");
pub const BISECT_RUN_FIELD: Text = Text::new("bisect-run-field");
pub const BISECT_RUNNING: Text = Text::new("bisect-running");
pub const BISECT_BAD_COMMAND: Text = Text::new("bisect-bad-command");

pub fn bisect_status(remaining: usize, steps: usize, testing: &str) -> String {
    msg!("bisect-status", remaining, steps, testing)
}

pub fn bisect_found(commit: &str) -> String {
    msg!("bisect-found", commit)
}

// Review in the app (N3a)
pub const LINE_COMMENTS: Text = Text::new("line-comments");
pub const LINE_COMMENTS_NONE: Text = Text::new("line-comments-none");
pub const SUGGESTED_CHANGE: Text = Text::new("suggested-change");
pub const CMD_COMMENT_ON_LINE: Text = Text::new("cmd-comment-on-line");
pub const CMD_SUGGEST_CHANGE: Text = Text::new("cmd-suggest-change");
pub const LINE_COMMENT_TITLE: Text = Text::new("line-comment-title");
pub const SUGGEST_TITLE: Text = Text::new("suggest-title");
pub const REPLY_TITLE: Text = Text::new("reply-title");
pub const REPLY_TIP: Text = Text::new("reply-tip");
pub const SUGGEST_PLACEHOLDER: Text = Text::new("suggest-placeholder");
pub const COMMENT_NEEDS_TEXT: Text = Text::new("comment-needs-text");
pub const REVIEW_OPEN_FROM_PR: Text = Text::new("review-open-from-pr");
pub const REVIEW_PICK_NEW_LINE: Text = Text::new("review-pick-new-line");

// Notifications (N3b)
pub const NOTE_APP: Text = Text::new("note-app");
pub const TB_NOTES: Text = Text::new("tb-notes");
pub const CMD_NOTICES: Text = Text::new("cmd-notices");
pub const NOTES_TITLE: Text = Text::new("notes-title");
pub const NOTES_NONE: Text = Text::new("notes-none");
pub const NOTES_CLEAR: Text = Text::new("notes-clear");
pub const NOTE_REVIEW_REQUESTED: Text = Text::new("note-review-requested");
pub const NOTE_CHECK_FAILED: Text = Text::new("note-check-failed");
pub const NOTE_MERGED: Text = Text::new("note-merged");
pub const SET_OS_NOTES: Text = Text::new("set-os-notes");
pub const SETH_OS_NOTES: Text = Text::new("seth-os-notes");
pub const SETK_OS_NOTES: Text = Text::new("setk-os-notes");

// Large repositories (N3c)
pub const CMD_SPARSE: Text = Text::new("cmd-sparse");
pub const CMD_TUNES: Text = Text::new("cmd-tunes");
pub const SPARSE_TITLE: Text = Text::new("sparse-title");
pub const SPARSE_PLACEHOLDER: Text = Text::new("sparse-placeholder");
pub const SPARSE_ON: Text = Text::new("sparse-on");
pub const SPARSE_OFF: Text = Text::new("sparse-off");
pub const SPARSE_SET: Text = Text::new("sparse-set");
pub const SPARSE_ALL: Text = Text::new("sparse-all");
pub const SPARSE_GO: Text = Text::new("sparse-go");
pub const SPARSE_CONFIRM: Text = Text::new("sparse-confirm");
pub const SPARSE_ALL_CONFIRM: Text = Text::new("sparse-all-confirm");
pub const SPARSE_NONE: Text = Text::new("sparse-none");
pub const SPARSE_DONE: Text = Text::new("sparse-done");
pub const TUNE_TITLE: Text = Text::new("tune-title");
pub const TUNE_NONE: Text = Text::new("tune-none");
pub const TUNE_MONITOR: Text = Text::new("tune-monitor");
pub const TUNE_MONITOR_WHY: Text = Text::new("tune-monitor-why");
pub const TUNE_MANY_FILES: Text = Text::new("tune-many-files");
pub const TUNE_MANY_FILES_WHY: Text = Text::new("tune-many-files-why");
pub const TUNE_ON: Text = Text::new("tune-on");
pub const TUNE_CONFIRM: Text = Text::new("tune-confirm");
pub const TUNE_DONE: Text = Text::new("tune-done");
pub const TUNE_NOTICE: Text = Text::new("tune-notice");
pub const CLONE_PARTIAL: Text = Text::new("clone-partial");
pub const CLONE_SPARSE: Text = Text::new("clone-sparse");

// Commit signing (N3d)
pub const CMD_SIGNING: Text = Text::new("cmd-signing");
pub const SIGNING_TITLE: Text = Text::new("signing-title");
pub const SIGNING_ON: Text = Text::new("signing-on");
pub const SIGNING_OFF: Text = Text::new("signing-off");
pub const SIGNING_NO_KEYS: Text = Text::new("signing-no-keys");
pub const SIGNING_EVERYWHERE: Text = Text::new("signing-everywhere");
pub const SIGNING_GO: Text = Text::new("signing-go");
pub const SIGNING_CONFIRM: Text = Text::new("signing-confirm");
pub const SIGNING_HERE: Text = Text::new("signing-here");
pub const SIGNING_ALL: Text = Text::new("signing-all");
pub const SIGNING_DONE: Text = Text::new("signing-done");
pub const SIG_VERIFIED: Text = Text::new("sig-verified");
pub const SIG_UNVERIFIED: Text = Text::new("sig-unverified");
pub const SIG_BAD: Text = Text::new("sig-bad");

// Workspaces (N3e)
pub const CMD_WORKSPACES: Text = Text::new("cmd-workspaces");
pub const CMD_SAVE_WORKSPACE: Text = Text::new("cmd-save-workspace");
pub const WS_TITLE: Text = Text::new("ws-title");
pub const WS_NONE: Text = Text::new("ws-none");
pub const WS_OPEN: Text = Text::new("ws-open");
pub const WS_STATUS: Text = Text::new("ws-status");
pub const WS_REMOVE: Text = Text::new("ws-remove");
pub const WS_REMOVE_TITLE: Text = Text::new("ws-remove-title");
pub const WS_REMOVE_BODY: Text = Text::new("ws-remove-body");
pub const WS_SAVE: Text = Text::new("ws-save");
pub const WS_SAVE_GO: Text = Text::new("ws-save-go");
pub const WS_NAME: Text = Text::new("ws-name");
pub const WS_NAME_NEEDED: Text = Text::new("ws-name-needed");
pub const WS_NOTHING_OPEN: Text = Text::new("ws-nothing-open");
pub const WS_DETACHED: Text = Text::new("ws-detached");
pub const WS_CLEAN: Text = Text::new("ws-clean");
pub const WS_FETCH_ALL: Text = Text::new("ws-fetch-all");

pub fn ws_repos(n: usize) -> String {
    msg!("ws-repos", n)
}

pub fn ws_changed(n: usize) -> String {
    msg!("ws-changed", n)
}

pub fn ws_saved(name: &str) -> String {
    msg!("ws-saved", name)
}

pub fn ws_fetched(ok: usize, failed: usize) -> String {
    match failed {
        0 => msg!("ws-fetched", ok),
        _ => msg!("ws-fetched-some", ok, failed),
    }
}

/// Bitbucket Cloud provider name.
pub const FORGE_BITBUCKET: Text = Text::new("forge-bitbucket");

/// The delete-branch dialog's warning: how many commits only this branch holds.
pub fn del_lost(n: usize) -> String {
    msg!("del-lost", n)
}

/// The second confirmation before deleting a branch whose commits are merged nowhere.
pub fn force_delete_desc(n: usize) -> String {
    msg!("force-delete-desc", n)
}
