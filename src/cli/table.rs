//! The command table: every CLI command, the one list `help --json`, `schema` and (later) the
//! skill are printed from. A test checks it against the argument parser's tree, so a command
//! cannot exist in one and not the other.

/// One command of the command line.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Spec {
    /// `group.verb` (or a lone word for the discovery commands); the `command` field of the
    /// JSON envelope.
    pub id: &'static str,
    pub summary: &'static str,
    /// Loses something when run: needs `--yes`, and `--dry-run` shows what would go.
    pub destructive: bool,
    /// Works on a repository (`--repo`, else `GIT_EZE_REPO`, else the current folder).
    pub needs_repo: bool,
    /// Needs the running app (the control channel).
    pub needs_gui: bool,
    /// What its `data` holds, in a few words.
    pub output: &'static str,
}

const fn spec(id: &'static str, summary: &'static str, output: &'static str) -> Spec {
    Spec {
        id,
        summary,
        destructive: false,
        needs_repo: false,
        needs_gui: false,
        output,
    }
}

const fn destructive(mut s: Spec) -> Spec {
    s.destructive = true;
    s
}

const fn repo(mut s: Spec) -> Spec {
    s.needs_repo = true;
    s
}

pub const COMMANDS: &[Spec] = &[
    spec(
        "version",
        "Versions of Git-eze, its CLI schema, and the git, gh and josh found",
        "{app, cli_schema, git, gh, josh}",
    ),
    spec(
        "help",
        "Every command, or one group's, with its summary",
        "{commands: [Spec]}",
    ),
    spec(
        "schema",
        "Every command with its arguments, output and safety, plus the exit codes",
        "{schema, envelope, exit_codes, commands: [Spec + args]}",
    ),
    spec(
        "settings.list",
        "Every app setting, or with --repo that repository's",
        "{scope, repo?, settings: {key: value}}",
    ),
    spec(
        "settings.get",
        "One setting by key (dotted for nested, e.g. layout.sidebar_width)",
        "{key, value}",
    ),
    spec(
        "settings.set",
        "Changes one setting; the value is JSON, or plain text for a string",
        "{key, value, changed}",
    ),
    destructive(spec(
        "settings.reset",
        "Puts one setting, or every setting, back to its default",
        "{keys: [key], changed}",
    )),
    spec(
        "settings.path",
        "The settings file and folders in use, and which come from an override",
        "{config_dir, file, cache_dir, data_dir, overridden}",
    ),
    spec("theme.get", "The theme", "{theme}"),
    spec(
        "theme.set",
        "Sets the theme: dark, light, midnight, paper or system",
        "{theme, changed}",
    ),
    spec(
        "theme.toggle",
        "Moves to the next theme, as the app's cycle command does",
        "{theme, changed}",
    ),
    spec(
        "repo.list",
        "Recent and pinned repositories",
        "{repos: [{path, pinned, recent}]}",
    ),
    repo(spec(
        "repo.pin",
        "Pins a repository to the top of the welcome screen and switcher",
        "{path, changed}",
    )),
    repo(spec("repo.unpin", "Unpins a repository", "{path, changed}")),
    spec(
        "repo.forget",
        "Takes a repository off the recent and pinned lists (its folder is untouched)",
        "{path, changed}",
    ),
    repo(spec(
        "repo.info",
        "A repository's folder, branch, object format and remembered choices",
        "{path, bare, branch, object_format, pinned, recent, prefs}",
    )),
    repo(spec(
        "status",
        "The branch, its upstream and the changed files",
        "{branch: {head, oid, upstream, ahead, behind}, files: [{path, orig_path, state, index, worktree}]}",
    )),
    repo(spec(
        "log",
        "Commits, newest first (HEAD, a revision, or --all)",
        "{commits: [{id, parents, author_name, author_email, author_time, subject}]}",
    )),
    repo(spec(
        "diff",
        "Unstaged (or --staged) changes as a patch",
        "{staged, files: [{path, patch}]}",
    )),
    repo(spec("stage", "Stages files, or --all", "{paths, changed}")),
    repo(spec(
        "unstage",
        "Unstages files, or --all",
        "{paths, changed}",
    )),
    repo(destructive(spec(
        "discard",
        "Throws away files' changes (untracked files are deleted)",
        "{paths, lost: [{path, state}]}",
    ))),
    repo(spec(
        "commit",
        "Commits what is staged (--amend and --no-verify need --yes)",
        "{id, subject, amend}",
    )),
    repo(spec(
        "branch.list",
        "Local and remote branches",
        "{branches: [{name, kind, target, current, upstream, ahead, behind, gone}]}",
    )),
    repo(spec(
        "branch.create",
        "Creates a branch",
        "{name, at, changed}",
    )),
    repo(spec(
        "branch.rename",
        "Renames a local branch",
        "{old, new}",
    )),
    repo(destructive(spec(
        "branch.delete",
        "Deletes a local branch (unmerged also needs --force)",
        "{name, target, merged}",
    ))),
    repo(spec(
        "branch.upstream",
        "Sets a branch's upstream",
        "{branch, upstream}",
    )),
    repo(spec(
        "checkout",
        "Switches to a branch, a remote branch, or a commit with --detach",
        "{target, branch, detached}",
    )),
    repo(spec("tag.list", "Tags", "{tags: [{name, target}]}")),
    repo(spec(
        "tag.create",
        "Creates a tag (annotated with -m)",
        "{name, at, annotated}",
    )),
    repo(destructive(spec(
        "tag.delete",
        "Deletes a local tag",
        "{name, target}",
    ))),
    repo(spec(
        "tag.push",
        "Pushes a tag to a remote",
        "{name, remote}",
    )),
    repo(spec(
        "remote.list",
        "Remotes and their URLs",
        "{remotes: [{name, url}]}",
    )),
    repo(spec("remote.add", "Adds a remote", "{name, url}")),
    repo(spec(
        "remote.set-url",
        "Changes a remote's URL",
        "{name, url, changed}",
    )),
    repo(destructive(spec(
        "remote.remove",
        "Removes a remote and its remote branches",
        "{name, url}",
    ))),
    repo(spec(
        "stash.list",
        "Stashes",
        "{stashes: [{selector, id, base, message, time}]}",
    )),
    repo(spec(
        "stash.save",
        "Stashes the uncommitted changes",
        "{changed}",
    )),
    repo(spec(
        "stash.apply",
        "Re-applies a stash and keeps it",
        "{stash}",
    )),
    repo(spec(
        "stash.pop",
        "Re-applies a stash and removes it",
        "{stash}",
    )),
    repo(destructive(spec(
        "stash.drop",
        "Deletes a stash",
        "{stash, message}",
    ))),
    repo(spec(
        "undo",
        "Takes back the last action on HEAD, never past a push",
        "{undoes, action, target}",
    )),
    repo(spec(
        "redo",
        "Does again what the last undo took back",
        "{target}",
    )),
    repo(spec(
        "fetch",
        "Fetches every remote and prunes deleted remote branches",
        "{}",
    )),
    repo(spec(
        "pull",
        "Pulls the current branch's upstream",
        "{mode}",
    )),
    repo(spec(
        "push",
        "Pushes the current branch (--force-with-lease and --no-verify need --yes)",
        "{branch, set_upstream, force}",
    )),
    repo(spec(
        "merge",
        "Merges a branch or commit into the current branch",
        "{rev, conflicts}",
    )),
    repo(spec(
        "rebase",
        "Replays the current branch's own commits on top of a revision",
        "{rev}",
    )),
    repo(spec(
        "cherry-pick",
        "Copies commits onto the current branch",
        "{revs}",
    )),
    repo(spec(
        "revert",
        "Makes a commit that undoes another",
        "{rev}",
    )),
    repo(spec(
        "reset",
        "Moves the current branch (--hard needs --yes)",
        "{rev, mode, from}",
    )),
    repo(destructive(spec(
        "drop",
        "Removes one commit from the current branch",
        "{rev, subject}",
    ))),
    repo(spec(
        "continue",
        "Goes on with the paused merge, rebase, cherry-pick or revert",
        "{operation}",
    )),
    repo(spec(
        "skip",
        "Skips the commit the paused operation stopped on",
        "{operation}",
    )),
    repo(destructive(spec(
        "abort",
        "Abandons the paused operation, putting the branch back",
        "{operation}",
    ))),
    repo(spec(
        "worktree.list",
        "Linked worktrees",
        "{worktrees: [{path, branch, head, bare, detached, locked, prunable}]}",
    )),
    repo(spec("worktree.add", "Adds a worktree", "{path, branch}")),
    repo(destructive(spec(
        "worktree.remove",
        "Removes a worktree (one with changes also needs --force)",
        "{path, changes}",
    ))),
    repo(spec("worktree.lock", "Locks a worktree", "{path}")),
    repo(spec("worktree.unlock", "Unlocks a worktree", "{path}")),
    repo(spec(
        "worktree.prune",
        "Forgets worktrees whose folders are gone",
        "{}",
    )),
    repo(spec(
        "file-history",
        "The commits that changed one file",
        "{path, commits: [{id, path, subject, author_name, author_time}]}",
    )),
];

/// The spec for `id`.
pub fn find(id: &str) -> Option<&'static Spec> {
    COMMANDS.iter().find(|s| s.id == id)
}

/// The groups (the part before the dot), and the lone commands, in table order.
pub fn top_level() -> Vec<&'static str> {
    let mut out: Vec<&str> = Vec::new();
    for s in COMMANDS {
        let top = s.id.split('.').next().unwrap_or(s.id);
        if !out.contains(&top) {
            out.push(top);
        }
    }
    out
}
