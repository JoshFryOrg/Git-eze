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

const fn gui(mut s: Spec) -> Spec {
    s.needs_gui = true;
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
        "{repos: [{path, name, pinned, recent}]}",
    ),
    repo(spec(
        "repo.pin",
        "Pins a repository to the top of the welcome screen and switcher",
        "{path, changed}",
    )),
    repo(spec("repo.unpin", "Unpins a repository", "{path, changed}")),
    repo(spec(
        "repo.alias",
        "Names a repository in the app only (its folder keeps its name); --clear takes it off, no name reads it",
        "{path, name, alias, changed}",
    )),
    spec(
        "repo.forget",
        "Takes a repository off the recent and pinned lists (its folder is untouched)",
        "{path, changed}",
    ),
    gui(spec(
        "repo.open",
        "Opens a repository in the running app (brought forward when already open)",
        "{path, tab?, opened}",
    )),
    spec(
        "repo.init",
        "Makes a folder a new repository (--branch names the first branch; --commit commits its files)",
        "{path, branch, committed}",
    ),
    spec(
        "repo.clone",
        "Clones a repository; --partial downloads file contents when needed, --sparse starts with the top files only",
        "{url, dest, partial, sparse}",
    ),
    repo(spec(
        "repo.info",
        "A repository's folder, branch, object format and remembered choices",
        "{path, name, bare, branch, object_format, pinned, recent, prefs}",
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
        "Unstaged (or --staged) changes as a patch, or --between A B: a run of commits together",
        "{staged, files: [{path, patch}]} or {from, to, files: [{path, status, patch}]}",
    )),
    repo(spec(
        "stage",
        "Stages files, or --all, or only --lines A-B of one file",
        "{paths, changed} or {path, from, to, lines, changed}",
    )),
    repo(spec(
        "unstage",
        "Unstages files, or --all, or only --lines A-B of one file",
        "{paths, changed} or {path, from, to, lines, changed}",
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
        "Deletes a branch here, on its remote (--remote) or both (--both); losing commits also needs --force",
        "{name, where, remote, lost: [{id, summary}], force}",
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
        "preview.reset",
        "What moving the current branch to REV would leave on no branch",
        "{safe, lost: [commit], moved, conflicts, remote_moved}",
    )),
    repo(spec(
        "preview.merge",
        "The commits merging REV brings in, and the files that would conflict",
        "{safe, lost, moved: [commit], conflicts: [path], stops_at: commit|null, remote_moved}",
    )),
    repo(spec(
        "preview.rebase",
        "The commits rebasing onto REV replays, and the files that may conflict",
        "{safe, lost, moved: [commit], conflicts: [path], stops_at: commit|null, remote_moved}",
    )),
    repo(spec(
        "preview.cherry-pick",
        "The commit cherry-picking REV copies, and the files that would conflict",
        "{safe, lost, moved: [commit], conflicts: [path], stops_at: commit|null, remote_moved}",
    )),
    repo(spec(
        "preview.force-push",
        "The remote commits a force-push would replace, and whether the remote moved",
        "{safe, lost: [commit], moved, conflicts, remote_moved}",
    )),
    repo(spec(
        "timeline.list",
        "What happened here, newest first: the reflog, dropped stashes and backups",
        "{moments: [{n, time, source, what, put_back?}]}",
    )),
    repo(destructive(spec(
        "timeline.put-back",
        "Puts moment N back (moving the current branch needs --yes)",
        "{moment, dry_run}",
    ))),
    repo(destructive(spec(
        "timeline.clear-backups",
        "Removes every backup the app saved before destructive actions here",
        "{cleared, dry_run}",
    ))),
    repo(spec(
        "commit-help",
        "Conventional commit types, the branch's issue key, git's commit template, and --type applied to --summary",
        "{types: [{type, what}], issue_key, prefill, template, summary?}",
    )),
    repo(spec(
        "why",
        "What happened to a line: every commit that changed it and the change request that brought it in",
        "{path, line, history: [{id, author, time, subject}], change_request?: {number, title?, url?}}",
    )),
    repo(spec(
        "suggest",
        "The next steps worth taking here: pull, push, resolve, continue, a branch for a detached HEAD",
        "{suggestions: [{id, command, cli}]}",
    )),
    repo(spec(
        "bisect.start",
        "Starts a bisect between BAD (has the problem) and GOOD",
        "{bisecting, remaining, steps, current, bad, good: [id], found}",
    )),
    repo(spec(
        "bisect.good",
        "Marks the commit being tested (or REV) fine",
        "{bisecting, remaining, steps, current, bad, good: [id], found}",
    )),
    repo(spec(
        "bisect.bad",
        "Marks the commit being tested (or REV) as having the problem",
        "{bisecting, remaining, steps, current, bad, good: [id], found}",
    )),
    repo(spec(
        "bisect.skip",
        "Skips the commit being tested (or REV)",
        "{bisecting, remaining, steps, current, bad, good: [id], found}",
    )),
    repo(spec(
        "bisect.status",
        "Where the bisect stands: commits and steps left, the commit being tested, the one found",
        "{bisecting, remaining, steps, current, bad, good: [id], found}",
    )),
    repo(spec(
        "bisect.run",
        "Lets a test command after -- decide every step (exit 0 fine, 125 skip)",
        "{bisecting, remaining, steps, current, bad, good: [id], found}",
    )),
    repo(spec(
        "bisect.reset",
        "Ends the bisect and goes back to where it started",
        "{bisecting, remaining, steps, current, bad, good: [id], found}",
    )),
    repo(spec(
        "view.list",
        "The saved graph views of this repository",
        "{views: [SavedView]}",
    )),
    repo(spec(
        "view.save",
        "Saves a named set of graph filters (refs with *, author, last N days, mainline, merges)",
        "{view, dry_run}",
    )),
    repo(spec(
        "view.delete",
        "Deletes a saved view",
        "{deleted, dry_run}",
    )),
    repo(spec(
        "view.show",
        "The commits a saved view shows today",
        "{view, commits: [commit]}",
    )),
    repo(spec(
        "stack.list",
        "The stacks of branches marked here, bottom first",
        "{stacks: [{base, branches}]}",
    )),
    repo(spec(
        "stack.mark",
        "Marks the chain of branches from --base up to TOP as a stack",
        "{stack: {base, branches}, dry_run}",
    )),
    repo(spec(
        "stack.forget",
        "Forgets the stack holding BRANCH; the branches stay",
        "{forgotten, dry_run}",
    )),
    repo(destructive(spec(
        "stack.rebase",
        "Replays the whole stack onto its base with --update-refs, each branch backed up",
        "{stack, dry_run}",
    ))),
    repo(destructive(spec(
        "stack.push",
        "Pushes every branch of the stack with a lease",
        "{stack, remote, dry_run}",
    ))),
    repo(spec(
        "stack.pr",
        "Opens a change request per layer, each based on the one below",
        "{layers: [{head, base?, url?, number?, created}]}",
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
        "Removes a worktree, never the main or open one (changes also need --force; --delete-branch deletes its branch)",
        "{path, branch, changes, delete_branch, lost}",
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
    repo(spec(
        "conflict.list",
        "Files in conflict, with their kind and how many conflicts their markers hold",
        "{conflicts: [{path, kind, ours, theirs, base, markers}]}",
    )),
    repo(spec(
        "conflict.take",
        "Takes one side's whole file (ours or theirs) and marks it resolved",
        "{path, side}",
    )),
    repo(spec(
        "conflict.resolve",
        "Marks a file resolved as it is (one with conflict markers needs --yes)",
        "{path}",
    )),
    repo(destructive(spec(
        "conflict.unresolve",
        "Puts a resolved file back in conflict, replacing its content with the markers",
        "{path}",
    ))),
    repo(spec(
        "submodule.list",
        "Submodules and where each stands",
        "{submodules: [{path, commit, state}]}",
    )),
    repo(spec(
        "submodule.update",
        "Initialises submodules and checks out their recorded commits",
        "{path}",
    )),
    repo(spec(
        "lfs.status",
        "Whether git lfs is installed and used, the tracked patterns and the LFS files",
        "{installed, version, used, patterns, files: [{path, oid, downloaded}]}",
    )),
    repo(spec(
        "lfs.track",
        "Tracks a pattern with LFS",
        "{pattern, changed}",
    )),
    repo(spec(
        "lfs.untrack",
        "Stops tracking a pattern",
        "{pattern, changed}",
    )),
    repo(spec(
        "lfs.locks",
        "Locked files",
        "{locks: [{id, path, owner, locked_at}]}",
    )),
    repo(spec("lfs.lock", "Locks a file", "{path}")),
    repo(spec(
        "lfs.unlock",
        "Unlocks a file (--force, someone else's, needs --yes)",
        "{path, force}",
    )),
    repo(spec(
        "folder-view.list",
        "The folder views made of this repository",
        "{views: [{folders, branch, path}]}",
    )),
    repo(spec(
        "folder-view.open",
        "Makes or refreshes the view of folders at a branch, through josh",
        "{folders, branch, path, sync}",
    )),
    repo(spec(
        "folder-view.update",
        "Refreshes a folder view from the repository",
        "{folders, branch, path, sync}",
    )),
    repo(spec(
        "folder-view.write-back",
        "Writes a folder view's new commits back to its branch",
        "{folders, branch, commits}",
    )),
    repo(destructive(spec(
        "folder-view.clear",
        "Deletes josh's refs and this repository's folder views",
        "{refs, views}",
    ))),
    repo(spec(
        "pr.list",
        "Open pull requests (--assigned, --review-requested or --all)",
        "{login, filter, pull_requests: [{number, title, author, draft, review, checks, head, base, url}]}",
    )),
    repo(spec(
        "pr.view",
        "One pull request: description, reviews, commits and files",
        "{number, title, body, author, state, draft, review, head, base, mergeable, url, labels, commits, files}",
    )),
    repo(spec(
        "pr.checkout",
        "Checks a pull request's branch out",
        "{number}",
    )),
    repo(spec(
        "pr.create",
        "Opens a pull request from the current branch",
        "{url, head, base, draft}",
    )),
    repo(spec(
        "pr.checks",
        "A pull request's checks",
        "{number, state, checks: [{name, workflow, state, link}]}",
    )),
    repo(spec(
        "pr.timeline",
        "A pull request's conversation: its comments and reviews, oldest first",
        "{number, items: [{kind, state, author, body, created_at, edited, url}]}",
    )),
    repo(spec(
        "pr.comments",
        "The comments on lines of a pull request's diff, by file and line",
        "{number, comments: [{id, author, path, line, body, suggestion, reply_to, url}]}",
    )),
    repo(spec(
        "pr.comment",
        "Comments on a pull request, or on a line of its diff (--path --line); --suggest makes it a suggested change",
        "{number, path, line, start_line, suggestion}",
    )),
    repo(spec(
        "pr.reply",
        "Answers a thread of comments on a line of a pull request's diff (the ID from pr comments)",
        "{number, id, thread}",
    )),
    repo(spec(
        "pr.labels",
        "Adds (--add) and takes away (--remove) labels on a pull request",
        "{number, add, remove, dry_run}",
    )),
    repo(spec(
        "pr.assign",
        "Assigns (--add) and unassigns (--remove) people on a pull request",
        "{number, add, remove, dry_run}",
    )),
    repo(spec(
        "pr.request-review",
        "Asks people to review a pull request (--add), or takes the request back (--remove)",
        "{number, add, remove, dry_run}",
    )),
    repo(destructive(spec(
        "pr.close",
        "Closes a pull request without merging (its branch stays)",
        "{number, state, dry_run}",
    ))),
    repo(spec(
        "pr.reopen",
        "Reopens a closed pull request",
        "{number, state, dry_run}",
    )),
    repo(spec(
        "pr.edit-comment",
        "Replaces the text of one of your comments on a pull request",
        "{number, id, dry_run}",
    )),
    repo(spec(
        "issue.labels",
        "Adds (--add) and takes away (--remove) labels on an issue",
        "{number, add, remove, dry_run}",
    )),
    repo(spec(
        "issue.assign",
        "Assigns (--add) and unassigns (--remove) people on an issue",
        "{number, add, remove, dry_run}",
    )),
    repo(spec(
        "issue.edit-comment",
        "Replaces the text of one of your comments on an issue",
        "{number, id, dry_run}",
    )),
    repo(spec(
        "pr.submit-review",
        "Sends comments on lines (--comments-file JSON) and an optional verdict as one review",
        "{number, comments, verdict, dry_run}",
    )),
    repo(spec(
        "pr.review",
        "Approves a pull request (--approve) or requests changes (--request-changes --body)",
        "{number, verdict}",
    )),
    repo(spec(
        "sparse.status",
        "Whether only some folders are checked out (sparse checkout), and which",
        "{enabled, cone, dirs}",
    )),
    repo(destructive(spec(
        "sparse.set",
        "Checks out only these folders and the files at the top (cone mode; changes git's config)",
        "{dirs, add, state}",
    ))),
    repo(destructive(spec(
        "sparse.add",
        "Adds folders to those checked out",
        "{dirs, add, state}",
    ))),
    repo(destructive(spec(
        "sparse.disable",
        "Checks every file out again",
        "{changed}",
    ))),
    repo(spec(
        "flow.list",
        "Your saved flows and this repository's; a flow file that can't be used is a problem",
        "{flows: [{name, from, asks, steps}], problems: [{from, problem}]}",
    )),
    repo(spec(
        "flow.show",
        "One saved flow's steps as written, and the values it asks for",
        "{name, from, asks, steps}",
    )),
    repo(spec(
        "flow.plan",
        "Every step of a flow filled in, as it would run now, with the plan's name",
        "{flow, from, plan, steps: [{do, branch, command, ...}], dry_run}",
    )),
    repo(destructive(spec(
        "flow.run",
        "Runs a saved flow, stopping at the first step that fails; a repository's flow also needs --plan",
        "{flow, from, plan, steps, states: [done | failed | not run], run?, dry_run}",
    ))),
    spec(
        "workspace.list",
        "The saved workspaces (named sets of repositories) and their folders",
        "{workspaces: [{name, repos}]}",
    ),
    spec(
        "workspace.save",
        "Saves a workspace of repository folders",
        "{name, repos, changed}",
    ),
    spec(
        "workspace.remove",
        "Removes a workspace from the list (the repositories stay)",
        "{name, changed}",
    ),
    spec(
        "workspace.status",
        "Each repository of a workspace: branch, ahead and behind, changed files",
        "{name, repos: [{path, branch, upstream, ahead, behind, changed, clean, error}]}",
    ),
    spec(
        "workspace.fetch",
        "Fetches every remote of each repository of a workspace",
        "{name, repos: [{path, ok, error}]}",
    ),
    spec(
        "workspace.pull",
        "Catches up each repository of a workspace, never merging or rebasing; the rest are left untouched with the reason (exit 1)",
        "{name, repos: [{path, branch, commits, left: null | {reason, detail}}]}",
    ),
    gui(spec(
        "workspace.open",
        "Opens a workspace's repositories in the running app, one tab each (exit 7 when it is not running)",
        "{name, opened, already_open, missing}",
    )),
    repo(spec(
        "signing.status",
        "Whether new commits are signed here, and with which format and key",
        "{sign_commits, format, key}",
    )),
    repo(spec(
        "signing.keys",
        "The SSH public keys and GPG signing keys on this computer",
        "{keys: [{kind, path | id, ...}]}",
    )),
    repo(destructive(spec(
        "signing.setup",
        "Signs every new commit with an SSH (--ssh FILE.pub) or GPG (--gpg ID) key; --global for all repositories",
        "{key, global, commands}",
    ))),
    repo(spec(
        "signing.check",
        "A commit's signature as git verifies it: verified, unverified, bad or none",
        "{id, signature, signer}",
    )),
    repo(spec(
        "tune.list",
        "Settings worth turning on in a large repository (file system monitor, many files)",
        "{files, suggestions: [{key, value}]}",
    )),
    repo(destructive(spec(
        "tune.apply",
        "Turns one suggested setting on in this repository's config",
        "{key, value, changed}",
    ))),
    repo(spec(
        "notifications.list",
        "What needs you now: reviews asked of you, and your pull requests with failing checks",
        "{login, notifications: [{kind, number, title, url}]}",
    )),
    repo(spec(
        "run.list",
        "The newest CI run of each pipeline for the checked-out commit",
        "{runs: [{id, pipeline, title, state, url}]}",
    )),
    repo(spec(
        "run.view",
        "One CI run's jobs",
        "{run, jobs: [{id, name, stage, state, url}]}",
    )),
    repo(spec(
        "run.log",
        "One job's whole log, colour codes taken out",
        "{run, job, cut, lines}",
    )),
    repo(spec(
        "run.rerun",
        "Runs a CI run's failed jobs again, or with --all every job",
        "{run, all, dry_run}",
    )),
    repo(destructive(spec(
        "run.cancel",
        "Stops a CI run still going",
        "{run, dry_run}",
    ))),
    repo(spec(
        "run.workflows",
        "What can be started by hand on a branch or tag, with the values each asks for",
        "{repo, ref, workflows: [{id, name, path, inputs: [{name, description, kind, required, default, options}]}]}",
    )),
    repo(destructive(spec(
        "run.start",
        "Starts a CI run by hand on a branch or tag",
        "{repo, workflow, ref, inputs: {name: value}, run, url, dry_run}",
    ))),
    repo(spec(
        "issue.list",
        "Open issues; --closed the latest closed, --mine yours (written or assigned)",
        "{issues: [{number, title, author, labels, assignees, url}]}",
    )),
    repo(spec(
        "issue.view",
        "One issue: body, state, labels, assignees and comments where the provider gives them",
        "{number, title, author, labels, url, updated_at, body?, state?, assignees?, comments?}",
    )),
    repo(spec(
        "issue.comment",
        "Comments on an issue (--body or --body-file)",
        "{number, dry_run}",
    )),
    repo(spec(
        "issue.close",
        "Closes an issue",
        "{number, state, dry_run}",
    )),
    repo(spec(
        "issue.reopen",
        "Reopens a closed issue",
        "{number, state, dry_run}",
    )),
    repo(spec(
        "issue.create",
        "Opens a new issue (--title, --body or --body-file)",
        "{url, dry_run}",
    )),
    repo(spec(
        "search",
        "Commits whose message, author, id, changes or paths match",
        "{query, commits: [Commit], more}",
    )),
    repo(spec(
        "blame",
        "Which commit last changed each line of a file",
        "{path, rev, lines: [{line, id, author, author_time, summary, text}]}",
    )),
    repo(spec(
        "show",
        "What one file's change in a commit is: kind, size, image or video size, PDF pages, archive entries",
        "{rev, path, old: Preview|null, new: Preview|null, entries: [{path, change, old_size, new_size}]|null}",
    )),
    repo(spec(
        "compare",
        "Two revisions: the files that differ and the commits only on each side",
        "{a, b, files: [{status, path, old_path}], only_a, only_b, count_a, count_b}",
    )),
    spec(
        "update.check",
        "Installed and latest versions of Git-eze, git, gh and josh",
        "{gh, tools: [{tool, installed, latest, waiting, note}]}",
    ),
    destructive(spec(
        "update.install",
        "Installs the latest Git-eze, or josh (through gh), checked against its SHA-256",
        "{what, version, path}",
    )),
    spec(
        "update.commands",
        "The commands that update git and gh on this computer",
        "{commands: [{tool, command, runnable}]}",
    ),
    spec(
        "account.list",
        "github.com accounts gh is signed in to, in the user's gh config and the app's folders",
        "{accounts: [{login, own_config}]}",
    ),
    repo(spec(
        "account.get",
        "The account the repository uses",
        "{login, own_config, chosen}",
    )),
    repo(spec(
        "account.use",
        "Makes the repository use one of the signed-in accounts",
        "{login, changed}",
    )),
    repo(spec(
        "account.git-status",
        "The name git signs in to the repository's HTTPS remote with, and who keeps its password (never the password)",
        "{host, name, keeper: nobody|plain-file|memory|helper, tokens_only}",
    )),
    repo(spec(
        "account.git-save",
        "Hands a name and a token or password, read from standard input, to the user's git to keep",
        "{host, name, dry_run}",
    )),
    destructive(repo(spec(
        "account.git-forget",
        "Has git forget the login kept for a name",
        "{host, name, dry_run}",
    ))),
    spec(
        "ai.status",
        "Whether AI assistance is on here, the profile, and whether its AI is signed in (never a token)",
        "{enabled, off_reason?, profile, found, program?, version?, signed_in, email?, company?, billing?}",
    ),
    spec(
        "ai.key-set",
        "Sets up Claude through Anthropic's API with a key read from standard input, kept by the system's password store; requests are charged",
        "{company, model, dry_run}",
    ),
    destructive(spec(
        "ai.key-remove",
        "Removes the API key and stops using Anthropic's API",
        "{company, dry_run}",
    )),
    repo(spec(
        "ai.commit-message",
        "Suggests a commit message for the staged changes through the user's claude; sends only with --yes, never commits",
        "{subject, body, message, cost_usd?} or, without --yes, {files, skipped, bytes}",
    )),
    repo(spec(
        "ai.conflict",
        "Suggests a resolution for each conflict in a file; sends only with --yes; --save writes them in (not marked resolved)",
        "{path, suggestions: [{index, resolution, low_confidence, explanation}], saved, conflicts_left}",
    )),
    repo(spec(
        "ai.explain-error",
        "Explains a failed git command from its command line and error text; prints a fix, never runs it",
        "{explanation, steps, command?}",
    )),
    repo(spec(
        "ai.pr-text",
        "Suggests a pull request title and description from the branch's commits and diff",
        "{title, body}",
    )),
    repo(spec(
        "ai.explain",
        "Explains one commit from its message and diff",
        "{summary, points}",
    )),
    repo(spec(
        "ai.summarize",
        "Release notes for a range from its commit messages (no diffs)",
        "{sections: [{title, items}], markdown}",
    )),
    repo(spec(
        "ai.branch-name",
        "Suggests branch names for a description; each checked by git check-ref-format",
        "{names}",
    )),
    repo(spec(
        "ai.stash-message",
        "Suggests a stash message for the uncommitted changes",
        "{message}",
    )),
    repo(spec(
        "ai.rebase-plan",
        "Suggests a tidy-up of the commits after a base, as a todo for rebase -i --todo; a drop is only suggested",
        "{steps: [{id, action, message?, drop_suggested, reason}], todo}",
    )),
    repo(spec(
        "ai.review",
        "Reviews the staged changes for likely mistakes; lists findings, changes nothing",
        "{findings: [{path, line?, severity, message}]}",
    )),
    repo(spec(
        "ai.commit-split",
        "Suggests how to split the uncommitted changes into several commits, as a plan to edit; commits nothing",
        "{base, tree, changes: [{id, path, part?, parts?}], commits: [{message, changes: [id]}], left: [id]}",
    )),
    destructive(repo(spec(
        "ai.commit-split-apply",
        "Makes the commits of an `ai commit-split` plan (--plan file or -); stops at the first that fails and keeps those made",
        "{commits: [id], left: [id]}",
    ))),
    gui(spec(
        "window.list",
        "The running app's windows and their tabs",
        "{windows: [{id, title, tabs: [Tab]}]}",
    )),
    gui(spec(
        "window.new",
        "Opens a window, with a tab for a repository when given",
        "{path}",
    )),
    gui(spec("window.focus", "Brings a window forward", "{id}")),
    gui(spec(
        "tab.list",
        "The running app's tabs",
        "{tabs: [{id, window, path, title, active}]}",
    )),
    gui(spec(
        "tab.open",
        "Opens a repository in a tab (brought forward when already open)",
        "{path, tab?, opened}",
    )),
    gui(spec("tab.focus", "Brings a tab forward", "{id}")),
    gui(spec(
        "tab.close",
        "Closes a tab (the app asks first about unsaved edits)",
        "{id}",
    )),
    gui(spec(
        "tab.move",
        "Moves a tab to another window (--window) or a new one (--new-window)",
        "{id, changed}",
    )),
    gui(spec(
        "log-commands",
        "Every git, gh and josh command the running app's tabs have run this session; --follow streams new ones until interrupted (JSON lines with --json)",
        "{commands: [{window, tab, index, command, exit, ms, background}]}",
    )),
    spec(
        "skill.print",
        "The git-eze Claude Code skill and its command reference, for this program",
        "{skill, reference}",
    ),
    spec(
        "skill.path",
        "Where skill install writes the skill, and whether it is there",
        "{user_skill_dir, installed}",
    ),
    spec(
        "skill.render",
        "Writes the skill's SKILL.md and reference.md into a folder",
        "{dir}",
    ),
    spec(
        "skill.install",
        "Writes the skill into ~/.claude/skills/git-eze (replacing one needs --yes)",
        "{dir}",
    ),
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
