# Git integration

Written by agents and can be wrong: the maintainer is the authority. Reasoning and traps: the
`git-eze-git-integration` skill.

- **Every command goes through `Runner`** (`src/git/runner.rs`) and is recorded in the `CommandLog`, with any
  password in an address shown as `***`. Never spawn
  `git` or `gh` any other way. Reason: the command log is the product's promise that anything the app did can be
  pasted into a terminal, and one spawn point is where `Mode` is applied.
- **An AI suggestion is written only by the app's typed writes after the user accepts it** (`decisions/ai-assist.md`):
  the provider runs with no tools and returns text; nothing it says is run as a command.
- **File previews only read** (`decisions/file-preview.md`, 2026-12-16): stored copies through `git::blob` (`cat-file
  --batch` via `Runner::run_head`, `Mode::Background`, logged), the work-tree file through
  `app::file_edit::read_head`; past the 10 MB cap (D4) only the first megabyte is read until the user presses
  "Preview anyway". Archives are listed, never extracted; decoders are pure functions on capped bytes. Reason:
  repository content is untrusted, and a preview must never write or fetch.
- **A branch that is not checked out moves only by `git fetch . <ref>:refs/heads/<branch>`** (`git::other_branch`),
  never `git update-ref` or `branch -f`: git refuses it when the two have parted and when any worktree has the branch
  open. Pushing one names both ends (`refs/heads/x:refs/heads/x`): a branch made from `origin/main` follows it, and a
  bare push could land on `main`. Reason: the working tree is untouched, and neither can lose a commit.
- **A pull updates submodules only where nobody chose otherwise** (`git::submodule::left_behind`; on by default,
  `update_submodules`): those in step before the pull, and new ones. One already at another commit, or never set up
  here, is left alone. Reason: `git submodule update` moves what is checked out inside, which may be somebody's work.
- **Commands are argument vectors, never shell strings.** User text goes in as an argument or a file
  (`git commit -F <tempfile>`); paths come after `--`; revisions end with `--` so a file named like a ref is never
  read as one. Branch names are checked with `git check-ref-format --branch` before use. Reason: no quoting bugs,
  no injection, identical on every OS.
- **Parse machine formats only**: `-z`, `--porcelain=v2`, `--format` with separators, `gh --json`. Never human
  output. **Each parser is a pure function with fixture tests in its own module** (`status.rs`, `log.rs`,
  `refs.rs`, `diff.rs`, `patch.rs`). Reason: human output changes with locale, colour and version; a format
  change shows up as a failing parser test.
- **Never assume an object id's length or a fixed set of formats** (maintainer's requests, 2026-12-15: SHA-256
  natively, and be ready for future formats). Parsers take ids as git printed them; a check uses
  `git::oid::is_full_id` (any even hex length 40..=128); a length the repository needs (the null id) comes from
  `Repo::format.hex_len()`, read from git when the repository opens; short ids use `Repo::abbrev` (from
  `git rev-parse --short`), never a fixed slice. The format's name decides nothing except a feature known not to
  work with it (folder views need SHA-1); an unknown format gets everything else, marked untested. During an
  interop transition (`extensions.compatObjectFormat`) the main format drives everything. Tests run against both
  formats (`GIT_EZE_TEST_OBJECT_FORMAT=sha256`). Reason: git 3.0 plans SHA-256 as the default for new repositories,
  and an id check that hard-codes 40 fails silently on every SHA-256 repository.
- **Background reads use `Mode::Background`** (`GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`). Only user
  actions use `Mode::User`. Reason: a plain `git status` refreshes the index and takes `index.lock`, colliding with
  the user's own terminal and retriggering the file watcher in a loop (plan review, 2026-12-14).
- **A dry run is the `Runner`'s, not each caller's** (`Runner::dry_run`, CLI phase 2, 2026-12-16): every
  `Mode::User` command is logged with `dry_run` set and not started, and answers with empty output; reads still
  run. So `--dry-run` shows the exact argument vectors a write would use without a second copy of each write's
  arguments. Reason: hand-built previews drift from the real call.
- **Redo outside the app comes from the reflog** (`reflog::redo_plan`): when HEAD's latest entry is an undo, the
  plan that undo carried out says what to go forward to (a checkout's undo has a bare `git-eze undo` subject, so
  only the plan before it can tell). The app keeps its own in-memory redo stack.
- **Git-eze never edits git's pointers or staging area itself** (refs, HEAD, index, config); those change only
  through the user's `git`. The `josh` program may add objects to the user's object store and keep its own
  private refs under `refs/josh/`, which never show as branches and which the app can clear (maintainer's decision,
  2026-12-14). The app's own backup refs are the one exception it writes itself, always through the user's
  `git update-ref` (next rule). In-progress state (merge, rebase, cherry-pick) is found with `git rev-parse --git-path`
  (`Repo::git_path`), never a `.git/` path. Reason: objects are content-addressed and append-only, so adding them
  cannot damage existing data, and unreferenced ones are removed by git's own gc; a separate copy would double disk
  use and make the first open slow on the large repos josh is most useful for; editing refs or the index by hand
  risks lock races with the user's terminal and breaks on newer ref formats (reftable, worktrees). `.git` is also a
  file in worktrees and submodules.
- **The one write the app starts by itself: git's commit-graph cache** (maintainer's request, 2026-12-15). When
  the first graph page is slow and there is no commit-graph file, `Repo::write_commit_graph` runs `git
  commit-graph write --reachable` (`Mode::Background`, logged), once per repository at a time, never while a
  merge, rebase or other operation is in progress, nor in a bare or read-only repository
  (`Repo::may_write_commit_graph`); `auto_commit_graph = false` in settings turns it off. Reason: it only adds
  cache files under `objects/info`, the same "objects may be added" ground as above; refs, HEAD, the index and
  config are untouched, and every git reads the file. Nothing that changes config, registers scheduled tasks or
  starts daemons (`git maintenance start`, `core.fsmonitor`) is ever run by the app.
- **Filtered history views run the `josh` program** (maintainer's decision, 2026-12-15, D10, replacing the
  built-in `josh-core` of 2026-12-14): through `Runner` like `git` and `gh`, so every call is in the
  `CommandLog`. The app uses the `josh` it installed (app data folder) ahead of one on `PATH`; with neither, the
  menu items are greyed out with "Install josh" beside them. Results reach the user's branches and remotes only
  through the user's `git`. Reason: `josh-core` could not be added (a dependency's every version was withdrawn,
  gitoxide issue #2939), while josh publishes release binaries.
- **josh never runs inside the user's repository** (phase 12b, D13 in the plan): josh's CLI works on a clone
  (`josh clone <url> <filter> <dir>`, its filter and refs kept in that clone's `.git/josh` and `refs/josh/`), and
  `josh remote add` would write the user's config. So each view lives in an app folder
  (`<data>/josh-views/<repo>/<view>/`): `staging.git`, made by the user's `git clone --bare --shared` (it borrows
  the repository's objects) and refreshed by `git fetch` run inside it, and `work`, josh's filtered clone of it.
  Write back is `josh push` into `staging.git`, then the user's `git fetch` of that branch as a fast-forward
  (`merge --ff-only` when it is checked out); a folder that moved on is refused with "rebase the view first".
  Every josh call has `--no-distributed-cache` (the cache reads and writes refs on the remote) and clones have
  `--no-forge`. josh prints human text only, so its output is never parsed: results are read back with git's
  machine formats (`rev-list --left-right --count`, `for-each-ref`). "Clear josh data" deletes `refs/josh/` in
  the repository through `git update-ref --stdin` and removes its views, confirmed. Reason: keeps the user's refs,
  index and config untouched by anything but their git, at the cost of josh's work clone copying the objects.
- **Destructive actions confirm** (hard reset, naming the branch, the commit and how many file changes and commits
  are lost; discard; drop a commit; delete a stash; delete a branch, and a second confirm before `-D` on an
  unmerged one; delete a tag or remote branch; detached checkout; skip hooks and retry); force push is
  `--force-with-lease --force-if-includes` only (below).
- **Where a paused rebase is** ("commit 2 of 3" on which branch, applying which commit) is read from git's own
  `rebase-merge` (`msgnum`, `end`) or `rebase-apply` (`next`, `last`) files, with `head-name` and `message`,
  read only (`history::rebase_progress_from`, pure); during a rebase HEAD is detached, so the graph shows a HEAD
  label on its commit (`ref_labels::head_label`), which no menu, drag or checkout acts on.
- **Interactive rebase is prepared by the app and never opens an editor** (phase 8): the todo is written by the
  app's own binary acting as `GIT_SEQUENCE_EDITOR` (`git-eze --sequence-editor`), paths quoted for `sh` by
  `rebase::sh_path`; reword and squash messages are applied by `exec git commit --amend -F <file>` lines. A
  range with merges asks once (maintainer, 2026-12-17: "Offer a choice"): keep them (`git rebase
  --rebase-merges`, no list, the default since nothing is lost) or flatten them and edit the list (merges left
  out, the commits git's own flattening rebase picks). The one-click rewrites (reword, move, squash) and the
  command line's todo file still refuse merges: they would flatten them unasked, and a todo of picks cannot say
  where a merge goes. It asks before rewriting pushed commits, and stashes uncommitted work (`--autostash`)
  after saying so. Reason: `GIT_EDITOR` is called per reword with nothing that
  identifies the commit (plan review, 2026-12-14), and `sh` splits an unquoted Windows path with spaces.
- **Working-tree files are written only by `app::file_edit`** (the editor, N2l, 2026-12-15): a path is resolved
  inside the work tree with links followed, anything under `.git` is refused, and a save goes to a temporary file
  beside the target that is renamed over it, keeping the line endings (the more common one in a mixed file), the
  BOM and UTF-8. Reason: these are the user's files, not git's; a half-written file or a changed line ending would
  show as noise in the next diff, and git's own files change only through git.
- **`git add` resolves a conflict even in a path an exclude pathspec names** (git 2.56, 2026-12-22): staging a
  folder lists its changed files on stdin instead (`Repo::stage_folder`).
- **Conflicts are resolved on the file's bytes** (phase 9): markers are parsed from the raw file (`git::conflict::Doc`), only the hunks the user resolves change, and a hand edit keeps every untouched line's bytes (`conflict::apply_edit`), so line endings and encodings survive. Resolutions are recorded only through git (`add`, `rm`, `checkout --ours|--theirs`, `update-index --cacheinfo` for a submodule) and undone with `checkout -m`, confirmed. Reason: rewriting a whole file would change line endings the user never touched and show as noise in the merge commit.
- **Undo never takes back a push** (maintainer's direction, phase 7): Undo is driven by HEAD's reflog
  (`git::reflog::plan`) and refuses when HEAD is on a remote and the undo would take it off the branch. Undo and
  redo run with `GIT_REFLOG_ACTION=git-eze undo|redo` so the next undo steps over them; they never discard work
  (`--soft`, `--keep`, or `--mixed` only when the files already match).
- **The undo timeline puts things back only with git's own non-destructive moves** (N1a, 2026-12-16):
  `git::timeline` reads HEAD's reflog with `--date=unix`, dropped stashes from `git fsck --unreachable
  --no-reflogs` (two-parent commits with git's `WIP on` / `On <branch>:` subject, not on the stash list) and the
  tab's `CommandLog` (the user's own successful commands, for the record only). "Put it back" is `reset --keep`
  (git refuses rather than overwrite uncommitted work), `git branch <name> <id>` for a branch deleted since it was
  last checked out, or `git stash store`; each is confirmed, and runs with `GIT_REFLOG_ACTION=git-eze put back`.
  A discarded file comes back byte for byte after what is there now is saved the same way.
  Reason: putting one thing back must never lose another.
- **Discard saves the file first** (maintainer, 2026-12-22: "let's build all of the features"): `git::discarded`
  writes the file as it was (and its staged version, as that commit's parent) into a commit built with an index of
  the app's own (`GIT_INDEX_FILE` in the temp folder, never the user's staging area), kept by a backup ref
  `<time>-discard/files/<id>`. The bytes on disk are what is kept (`hash-object --no-filters`) and written back
  (`app::file_edit::put_bytes`, never through a link): `git add` and `git restore` run line endings and filters,
  which do not always return the same bytes. Only a symbolic link, and a file staged and then
  deleted (its staged version is all there is), go through git. Discarding a hunk or lines saves the whole file. If saving fails, nothing is
  discarded. The toolbar's Undo puts the newest back while HEAD has not moved, the timeline any for 30 days.
  Reason: uncommitted work is the one thing git's own reflog cannot bring back.
- **Splitting the work into commits never writes a file** (2026-12-22): `git::split_commits` reads all uncommitted
  work into a tree through an index of the app's own (`GIT_INDEX_FILE` in the temp folder), builds each commit there
  from the bytes that were read (never a patch that could land elsewhere) and runs the user's `git commit`, hooks
  and signing included. Every change is in one commit or stays uncommitted, checked in code (`check`) whoever made
  the groups. It is refused when the files, the staging area, the commit or the branch checked out changed since they
  were read (two branches can be at one commit), and HEAD is checked again before each commit. A commit
  that fails stops it: those made stay, and the user's staging area has followed only the files they changed, never
  over something staged since the start. The copy of the index keeps the original's time: with a newer one git no
  longer looks again at files edited in the second they were staged.
  Reason: uncommitted work has no other copy, so the only safe way to rearrange it is not to touch it.
- **A switch asks about uncommitted changes only when git refuses it** (2026-12-22): `Repo::switch_to` tries the
  plain `git switch` and answers `Blocked` with nothing changed; the app then offers to bring the changes (stash,
  switch, pop, staged files staged again) or set them aside. Our stash is found by its id, never as `stash@{0}`,
  because worktrees share the list. A switch that then fails puts the changes back; changes that clash stay in the
  stash too. Reason: git carries most changes along by itself, so asking first is a needless question.
- **A risky action shows its preview in its confirmation** (N1b, 2026-12-16): reset, merge, rebase and force-push
  go through `Tab::confirm_with_preview`, which runs `Repo::preview` off the UI thread: commits left on no
  branch, remote branch or tag (`log HEAD ^target --not --branches --remotes --tags`, the moving branch excluded),
  commits brought in or replayed, files that conflict from `git merge-tree --write-tree --name-only -z` (objects
  only, never the working tree or index; a rebase replays each commit in order with `--merge-base=<commit>^` onto
  the tree the previous ones left and names the commit it stops at, `Preview::stops_at`; git before 2.40, a root
  commit or over 200 commits fall back to one whole-branch merge, "may conflict"), and for a
  force-push the remote commits replaced plus `remote_moved`. The button is danger when anything is lost, conflicts
  or the remote moved, primary otherwise. Reason: the user sees what goes before it goes.
- **Backup refs before every destructive action** (N1c; maintainer's D1 and D2, 2026-12-15): `git::backup` writes
  `refs/git-eze/backup/<unix time>-<action>/<what>` with `git update-ref` (a user action) inside the typed write
  itself, so the app and the command line both get it: `reset`, `merge`, `rebase` (plain and interactive), `drop`,
  `delete-branch`, `drop-stash` (`<what>` is `stash`), `force-push` (`remotes/<remote>/<branch>`, the last fetched tip of where the push goes, upstream set or not)
  and a timeline `put-back`. They sit outside `refs/heads` and `refs/tags`, so they are never pushed and never
  listed as branches (`refs.rs` reads only those); the private-refs graph walk excludes them. Each is a timeline
  moment; the first open of a repository in a run removes those older than 30 days (`prune_backups`,
  background); Settings, Advanced, Backups, "Clear backups" (confirmed) and `git-eze-cli timeline
  clear-backups --yes` remove them all. Reason: nothing the user does may depend on gc timing.
- **A force-push is `--force-with-lease --force-if-includes`, never `--force`** (N1d, 2026-12-16): refused when
  the remote moved since the last fetch, and also when a fetch (the app's background one included) brought in
  remote commits the branch never took in. The confirmation's preview warns in plain words when `ls-remote` shows
  the remote is not where the last fetch saw it (`Repo::remote_moved`); the command line prints the same warning
  and puts `remote_moved` in its data. Reason: a background fetch must not silently arm the lease.
- **Hooks run because the user's git runs them**; the app lists them read-only (`Repo::hooks`, which follows
  `core.hooksPath`), streams commit and push output (`Repo::commit_streamed`, `push_branch_with`) so hook output
  is seen live, and skips them (`--no-verify`) only from a failed hook's banner, confirmed.
- **Network commands stream** through `Runner::run_streaming` with `--progress`, so the user sees git's progress
  (and hook output) and can cancel; the timer's background fetch is `Mode::Background`.
- **The graph walks `--branches --remotes --tags HEAD`, not `--all`.** Reason: `--all` also walks private refs
  such as other tools' checkpoint refs, filling the graph with unrelated commits (phase 3, 2026-12-14).
- **The app suggests, never runs, `git commit-graph write`** (measured 2026-12-14: ~0.65 s vs ~0.13 s for a
  1,000-commit page on 100k commits).
- **Worktrees, submodules and LFS run through the user's git** (phase 12): `git worktree`, `git submodule`,
  `git lfs` are spawned by `Runner` like any command; LFS locks are read only on request (a network call), never
  on a timer; `git lfs install` is `--local` and asked first. A bare repository opens read-only for the work
  tree: actions that need files are off with the reason shown. Reason: the same promise as every other command
  (logged, pasteable), and no surprise network or config changes.
- **No hunk or line staging while a diff hides whitespace** (2026-12-15): the buttons are off with a plain note.
  Reason: a `-w` patch skips lines that did change, so a patch built from it stages the wrong thing or fails.
- **Tests never touch a real repo**: they use `tempfile` repos built by `git::repo::testutil` (`init`,
  `user_repo`, which fences off system and global config with a fixed identity). Tests needing "not a repo" set
  `GIT_CEILING_DIRECTORIES` through `Runner::env`. Reason: the maintainer's home folder is itself a git repo, and
  their real config (signing, hooks) must not leak into tests.

- **Stacked branches** (N2a, maintainer's feature 8 decision, 2026-12-16): each local branch's
  parent is stored in repository-local `branch.<name>.stackParent`, read and written only through
  the user's git and `Runner` (writes `Mode::User`). UI and CLI use the typed `Repo` stack methods.
  Legacy `RepoPrefs::stacks` is imported off the UI thread and cleared only after a successful import;
  conflicts, missing branches and write failures keep the settings copy and show the error.
  Chains reject cycles, duplicate parents and forks above a stack layer. Renames update child parent
  values after git moves the branch's own config section. Deleting a parent is refused until its stack
  is forgotten; deleting a top lets git remove that branch's config. Rebasing backs up every branch
  (N1c), checks out the top and runs
  `git rebase --update-refs <base>`, so the lower branches move with it; a push sends every branch in one
  `git push --force-with-lease --force-if-includes --set-upstream`; change requests go one per layer through
  `Forge`, each based on the layer below, skipping a layer that has one open (`git::stack`). Reason: one action
  for what would otherwise be a rebase, a push and a pull request per branch, in the right order.

- **Guided bisect** (N2h, 2026-12-16): every step is the user's `git bisect` (`start`, `good`/`bad`/`skip`,
  `run`, `reset`); the state is read back from git's own `refs/bisect/*` and `git rev-list --bisect-vars`
  (`git::bisect`; the commits still possible, `Bisect::range`, from `git rev-list <bad> --not <good>...`, shaded
  in the graph), never kept by the app. A test command is split into words (`ops::command_words`) and handed to
  `git bisect run` as an argument vector, never a shell. Stopping asks first. Reason: the bisect survives a
  restart and the user's terminal sees the same bisect.
- **Large repositories (N3c) change config only through the user's git, after a confirmation** (`git::large`):
  sparse checkout is always cone mode (`git sparse-checkout set --cone`, `add`, `disable`), typed folders are
  cleaned and refused when they start with `-` or hold `..` (`parse_dirs`); the suggested settings are only
  `TUNE_KEYS` (`core.fsmonitor`, where git has its own monitor, from 20,000 tracked files; `feature.manyFiles`
  from 100,000), set with `git config --local`. The suggestion is one quiet line when a large repository opens
  (asked at the moment of need), never a dialog by itself. A partial clone (`--filter=blob:none`) and a sparse
  start (`--sparse`) sit under the clone dialog's More options, closed by default. The command line asks `--yes`
  for every one of these changes.
- **Commit signing (N3d) is set up only through the user's git, after a confirmation that shows the commands**
  (`git::signing::setup_commands`: `gpg.format`, `user.signingkey`, `commit.gpgsign`), in this repository's config
  by default, every repository's (`--global`) only when the user ticks "For all my repositories". Keys are found
  from `~/.ssh/*.pub` (public halves only; a private key file is never opened) and `gpg --list-secret-keys
  --with-colons` through `Runner`. Signatures are git's own verdict (`%G?` through `git log --no-walk --stdin`,
  `Mode::Background`), read for the newest 300 commits of the graph and for the selected commit; the app never
  verifies anything itself.
- **Saved flows** (`app::flows`; the maintainer's answer C, 2026-12-22, `decisions/release-flows.md`):
  - **Only a person's own flows** (`flows.toml` in the config folder) may run a program or start a CI run. A
    repository's `.git-eze/flows.toml` holds git steps only.
  - **The repository's file is hostile input.** It is read whole or refused whole (`flows::file`): an unknown field or
    step, a command step, a name that begins with `-` or that git would refuse, a hidden character, or more than the size
    limits. Never skip the part that is wrong: a flow missing a step is a different flow.
  - **What was confirmed is what runs.** `flows::run::start` reads the file and the repository again and compares the
    whole plan; any difference runs nothing and shows the new plan. Before each pull, merge, push and tag it checks the
    branch checked out is still the planned one, as a program step can switch it.
  - **No second implementation**: a step calls the function its button calls. It never forces a push, never skips a hook
    and never stashes. A step that can't work in this repository is said before anything runs.
  - **A push goes where the preview says.** When git's settings send a plain push elsewhere, or a remote's own `push` or
    `mirror` lines change or force what is pushed (`git::push_config`), the step is refused, not guessed at.
  - **A command step is one program and its arguments**, found once on `PATH` (never the current folder), shown by its
    full path and run through `Runner` with `say_output`, so a failure says what the program printed.

## The terminal

The built-in terminal (`src/terminal/`, `ui::terminal`, `ui::tab::terminal`; maintainer, 2026-12-22: "We should add
a built-in terminal.") starts the user's own shell. Reasoning and traps: `git-eze-terminal`.

- **"Every command is logged" is about what the app runs.** The user runs the terminal's commands, so the shell is
  not started through `Runner`, nothing typed or shown is in the command log, and nothing of it is written to any
  file or sent anywhere. Reason: people type passwords into a terminal; a log of it would be a stored secret
  (`logging::allowed` also stops the emulator's own debug messages, which hold output). The app itself never types a command into it, and never reads it to learn something: it notices a commit made there as
  it notices one made in any terminal, through the repository's file watcher.
- **It starts only when the user opens it**, in the repository's folder, with a full program path (never one
  looked up in that folder, where a cloned project could plant one).
- **What is printed is hostile.** Everything passes `terminal::filter` before the emulator. No escape sequence may
  reach the clipboard, the window's title, a file, a program or any setting; only `http` and `https` links are kept,
  opened by Ctrl or Cmd with a click, and one whose text shows another address asks first. New sequences are let
  through one at a time, each with a test. Reason: showing a file or a commit message must never do anything.
- **Everything has a limit**: lines kept (`SCROLLBACK`), links, marks on a character, answers waiting for the
  program. Reason: a program that prints without end must not freeze the window or fill memory.
- **Nothing is left running.** Closing a terminal, tab or window ends its console programs, after asking when
  something other than a shell runs, in front, in the background or paused; a program with a window of its own,
  opened from the shell, stays (on Windows, where that can be told), and so does one started with `nohup`.
  Updating the app names those programs, in every window, in its own confirmation.
- **Text that would run on pasting asks first**, unless the program says it takes pasted text whole.
