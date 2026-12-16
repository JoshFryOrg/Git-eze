//! The command line's exit codes. Stable: an agent branches on them, so a code never changes
//! meaning; a new one is added at the end. `schema` lists them.

/// Done.
pub const OK: i32 = 0;
/// git, gh or josh refused; its words are in `error.stderr`.
pub const REFUSED: i32 = 1;
/// The command line was wrong: an unknown command, flag, key or value.
pub const USAGE: i32 = 2;
/// A destructive command was given without `--yes`; nothing ran.
pub const NEEDS_CONFIRM: i32 = 3;
/// Not found: the repository, branch, tab or file named.
pub const NOT_FOUND: i32 = 4;
/// A precondition failed: a dirty tree, an operation in progress, an undo past a push.
pub const PRECONDITION: i32 = 5;
/// A program it needs (git, gh, josh) is missing or too old.
pub const TOOL_MISSING: i32 = 6;
/// The command needs the running app and none answered.
pub const GUI_NOT_RUNNING: i32 = 7;
/// A merge, rebase or cherry-pick stopped on conflicts.
pub const CONFLICT: i32 = 8;

/// Every code with its name and meaning, for `schema`.
pub const ALL: [(i32, &str, &str); 9] = [
    (OK, "ok", "done"),
    (
        REFUSED,
        "refused",
        "git, gh or josh refused; its words are in error.stderr",
    ),
    (
        USAGE,
        "usage",
        "the command line was wrong: an unknown command, flag, key or value",
    ),
    (
        NEEDS_CONFIRM,
        "needs_confirm",
        "a destructive command without --yes; nothing ran",
    ),
    (
        NOT_FOUND,
        "not_found",
        "the repository, branch, tab or file named was not found",
    ),
    (
        PRECONDITION,
        "precondition",
        "a precondition failed: a dirty tree, an operation in progress, an undo past a push",
    ),
    (
        TOOL_MISSING,
        "tool_missing",
        "git, gh or josh is missing or too old",
    ),
    (
        GUI_NOT_RUNNING,
        "gui_not_running",
        "the command needs the running app and none answered",
    ),
    (
        CONFLICT,
        "conflict",
        "a merge, rebase or cherry-pick stopped on conflicts",
    ),
];
