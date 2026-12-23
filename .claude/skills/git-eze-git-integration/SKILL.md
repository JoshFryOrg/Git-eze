---
name: git-eze-git-integration
description: >-
  Use in Git-eze before adding or changing any git or gh call, a parser of git output, a typed read on Repo or a
  write in git::ops, the patch builder, the graph lane layout, or a git test; and when debugging "index.lock
  exists", a prompt hanging, a parser failing after a git upgrade, or the graph showing unexpected commits. For
  where code goes and the gate use git-eze-gate-and-structure.
---

last-verified: 2026-12-16

# Git-eze: the git integration

Written by agents and can be wrong: the maintainer is the authority. A living file: the change that makes it wrong
updates it in the same commit. The rules are in `rulebook/git-integration.md`; this skill carries why, the
mechanism map and the traps.

## Why the CLI, not a library

The app runs the user's own `git` and `gh` so it behaves exactly like their terminal: hooks, `includeIf`, LFS,
signing, credential helpers, `safe.directory`, `gh auth`. It stores no credentials (Bitbucket Cloud consumes one transiently under the authorized network exception). The cost is process spawns
and parsing; it is kept down by batching (one `git log` per graph page, one `git status --porcelain=v2 -z` per
refresh) and parsing only machine formats. A move to libgit2 or gitoxide for reads needs a recorded benchmark.

## Mechanism map (one home per guarantee)

| Guarantee | Where |
| --- | --- |
| One spawn point, every command logged | `git::runner::Runner::{run, run_with_input, run_accepting, run_streaming}`, `CommandLog`, `LogEntry` |
| Progress and cancel for long commands | `Runner::run_streaming` + `runner::Progress` (last `--progress` line, `cancel()` kills the child, `GitError::Cancelled`) |
| Pasteable command in the log | `git::runner::display_command` (POSIX quoting) |
| No locks or prompts for background reads | `Runner::command`: `Mode::Background` sets `GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0` |
| Untranslated output | `Runner::command` sets `LC_ALL=C`, `LANG=C` |
| The folder decides the repository | `Runner::command` clears `REPO_VARS` (`GIT_DIR`, `GIT_INDEX_FILE`...), which a hook or a shell may have set (2026-12-22). `cli::Context::repo` alone passes `GIT_INDEX_FILE` back on for the current folder, so a hook sees the index `git commit -a` made for it |
| Passwords in addresses | `hide_passwords`, in `display_command`, `readable` (every stderr) and `Progress`: the log, errors and progress show `name:***@host`. A new place that keeps a program's words goes through it |
| No console window flashing on Windows | `Runner::command`: `CREATE_NO_WINDOW` |
| Exit codes that are not failures | `Runner::run_accepting` (e.g. `git diff --no-index` exits 1) |
| Typed reads | `git::repo::Repo` (`status`, `refs`, `log_page`, `commit_files`, `patch`, `git_path`, `github_repo`) |
| Typed writes, all `Mode::User` | `git::ops` (`stage`, `unstage`, `discard`, `apply`, `commit_streamed`, `add_to_gitignore`); `git::branch_ops` (checkout, branches, tags, upstream, `fetch_all`, `pull` with `PullMode`, `push_branch_with`, `clone`); `git::rebase` (`interactive_rebase`); `git::history` (`reset` with `ResetMode`, `revert`, `cherry_pick`, `reword_head`, `drop_commit`, `merge`, `rebase_onto`, `continue_op` / `skip_op` / `abort_op`, `create_patch`, `apply_patch_file`); `git::stash` (`stash_push`, `stash_apply`, `stash_pop`, `stash_drop`); `git::reflog::run_undo` |
| Switching with changes about | `git::switch::{To, Changes, Switched}`, `Repo::switch_to`: a new way to switch goes through it, so it can answer `Blocked` |
| Discard that can be put back | `git::discarded` (`Repo::{save_file, put_file_back}`), called by `Repo::discard` and before a hunk or line discard |
| Several commits from the uncommitted work | `git::split_commits`: `Repo::read_work` (`Work`: files and numbered `changes`), `check` (pure), `Repo::commit_groups` (`Made`: commits, and why it stopped), `carry` (pure: the groups over the work as it is after a stop). A file staged in part, renamed, new, deleted, binary or over 100 hunks is one change. `Runner::dry_run` cannot preview it (each commit needs the one before), so the command line's dry run only checks the plan |
| Interactive rebase | `git::rebase`: `build` / `render` / `parse_todo` (pure), `Repo::rebase_range` (merges counted apart, `RebaseRange::merges`; refuses a base off the branch or nothing to do), `Repo::rebase_keeping_merges` (`--rebase-merges`, no list), `Repo::interactive_rebase` with `GIT_SEQUENCE_EDITOR` = our binary's `--sequence-editor` helper (`helper_main`, called first in `main`); `rebase::shortcuts` for reword / move / squash |
| Conflicts | `git::conflict`: `parse_unmerged` (`ls-files -u -z`), `classify`, `Doc::parse` / `render` / `resolve` (bytes, round trip exact), `apply_edit` (hand edits keep untouched lines' bytes), `Repo::{conflict, save_resolution, take_side, keep_file, delete_file, take_submodule, reopen_conflict, merge_tool, run_merge_tool}` |
| In-progress operation | `Repo::in_progress` (`history::in_progress_from`, pure) over `git rev-parse --git-path` markers |
| Undo / redo plan, pure | `git::reflog::{parse, plan}` (`Plan`, `Action::{Soft, Keep, Restore, Checkout}`, `NoUndo`); push guard `Repo::undo_unpushes` |
| Stashes in the graph | `Repo::graph_page` walks the stash commits as extra tips; `log::hide_stash_internals` drops their index/untracked commits and cuts each stash to its base; `RepoState::listed` is the next `--skip` |
| Hooks list | `Repo::hooks` (`--git-path hooks`, follows `core.hooksPath`), `hooks::{hook_names, blocking_hooks}` |
| Parsers, pure | `status.rs` (porcelain v2 -z), `log.rs` (`--format` with separators), `refs.rs` (incl. `parse_track`, `split_remote`), `diff.rs` (`diff-tree -z`), `patch.rs` (unified diff), `reflog.rs` and `stash.rs` (`--format` with separators), `history::parse_numstat` (`apply --numstat -z`) |
| Lane layout, pure | `graph::Layout::row` producing `graph::Row` |
| GitHub through `gh` | `github::Gh` (reads Background, actions User, `GH_PROMPT_DISABLED`), `github::args` (argv, `-R` always, bodies via `--body-file`), `github::model` (pure `--json` parsers, `CheckState`, `rollup`), `github::availability` / `problem`; git side in `git::pulls` (`messages_between`, `publish_branch`, `range_files`, `fetch_pr_head`, `PatchSource::Range`); tests through `github::fake::FakeGh` |
| Graph walk and filters | `git::log::Walk` (`revs`, `limits`, `first_parent`, `merges_only`, `private_refs` from settings: `--exclude=refs/stash --all`), `log::page_args`; first-parent pages keep one parent per commit; `Repo::graph_page(walk, ...)` flattens rows when `!walk.keeps_lines()` |
| Browse and whole files | `Repo::tree_files` (`ls-tree -r -z --name-only`), `Repo::blob_at` (`cat-file blob rev:path`, `:path` = index), `PatchSource::Blob` (read by `patch_with_context` and shown through `diff::whole_file_patch`), `PatchSource::args_with` (`--unified=N` for the diff's Whole file, plus whitespace flags) |
| Search, history, blame, compare | `git::search` (`args`, `parse_ids`, `keep_whole_words` for whole-word message / author search, `Repo::search` through `run_streaming` so it can be cancelled), `git::file_history`, `git::blame` (porcelain parser, ignore-revs), `git::compare` (`Repo::compare`, `resolve_commit`, `commit_message`, `checkout_file`), `PatchSource::Between` |
| Worktrees | `git::worktree` (`parse` of `list --porcelain -z`, `held_elsewhere`, `same_path`, `Repo::{worktrees, worktree_changes, add_worktree, remove_worktree, lock_worktree, unlock_worktree, prune_worktrees}`, `is_held_error`, `is_dirty_error`) |
| Submodules | `git::submodule` (`parse_status`, `subproject_change`, `parse_summary`, `Repo::{submodules, update_submodules, submodule_summary}`); dirt from `status::Status::dirty_submodules` |
| Git LFS | `git::lfs` (attributes, pointers, `pointer_change`, JSON parsers, `Repo::lfs_*`), all through `Runner` |
| Bare repositories | `Repo::bare` (from `rev-parse --is-bare-repository`), empty `status` |
| Folder views (josh) | `josh::Josh::{open_view, update, write_back, split}`, `josh::clear`, `josh::args` (argv, `filter`), `josh::{locate, view_of, list_views, parse_meta, parse_refs, parse_counts}`; tests through `josh::fake::FakeJosh` and the real round trip with `GIT_EZE_TEST_JOSH` |
| Sign-in | `github::signin_flow` (`Screen`, `suggested_features`, `summary`, `device_prompt`, `problem`), `github::token_login` (`paste_login` to gh's stdin, `browser_login` with no terminal, `install_argv`, `helper_value` / `use_account_for_git` repo-local helper, `parse_status` / `findings`), `github::permissions` (`needs`, `minimum`, `refusal`) |
| Object ids and format | `git::oid` (`ObjectFormat`, `is_full_id`, `is_id_prefix`, `short`), `Repo::{format, abbrev}` read in `Repo::open` |
| Test repos | `git::repo::testutil::{init, init_sha256, user_repo, git, test_format, sha256_supported}`; `GIT_EZE_TEST_OBJECT_FORMAT=sha256` makes every `git init` in tests SHA-256 |

## Traps

- **A file's stored copy for a preview is read by `Repo::read_blob`** (`git::blob`): `git cat-file --batch` with
  the object name on stdin, through `Runner::run_head`, which stops the program after the cap so a 500 MB file
  costs its header and first megabyte. Never `blob_at` (`cat-file blob`, whole file in memory) for a preview, and
  never write a temp file into the repository. `rev:path` with an empty rev is the staging area; `:2:path` and
  `:3:path` are a conflict's current and incoming versions. A path with a line break cannot go through `--batch`
  (it answers `None`).
- **`git status` takes `index.lock`** to refresh stat info unless `GIT_OPTIONAL_LOCKS=0`. Under the file watcher
  that collides with the user's terminal and retriggers the watcher in a loop. A new background read must use
  `Mode::Background`.
- **`--all` walks private refs** (other tools' checkpoint refs). The graph walks `--branches --remotes --tags HEAD`;
  HEAD is dropped and retried when unborn (`Repo::log_page`), and revisions end with `--`.
- **Unstage before the first commit**: `git restore --staged` needs HEAD, so `unstage` uses `git reset -q --`.
- **Untracked files have no diff in the index**: `PatchSource::Untracked` uses `git diff --no-index -- /dev/null
  <path>`, which exits 1 (accepted).
- **Whitespace in diffs**: `diff::Whitespace` (per repo, `RepoPrefs::diff_whitespace`) adds
  `--ignore-all-space`, `--ignore-space-change`, `--ignore-blank-lines`, `--ignore-cr-at-eol` as separate
  arguments after the subcommand (`PatchSource::args_with`). While any is on, hunk and line staging is off
  (`staging::staging_allowed`): the hidden patch is not the change (`ops::tests::a_whitespace_hidden_patch_is_not_the_change`).
- **Hunk and line staging**: `git::patch` parses the patch (the same parse the diff view draws) and builds a patch for `git apply --cached` (`ApplyTo`). It refuses: an empty selection, a partial
  change in a hunk touching `\ No newline at end of file`, part of a creation undone, part of a deletion done.
  A refused patch is never sent to git.
- **Commit messages** go through `git commit -F <tempfile>`, never `-m` with user text, so newlines and leading
  dashes survive.
- **In-progress state** (merge, rebase) is found through `Repo::git_path` (`git rev-parse --git-path`): `.git` is a
  file in worktrees.
- **Tests**: the maintainer's home folder is a git repo, and their global config may sign commits or run hooks.
  `testutil::user_repo` fences both off; use it for anything that commits.
- **`git commit-graph write`** speeds a large repo's first page about five-fold (measured 2026-12-14); the app shows
  a banner suggesting it and never runs it, because it writes into `.git`.

- **Unmerged delete and diverged pull are recognised from stderr** (`branch_ops::is_unmerged_error`,
  `is_diverged_error`), which is stable because the runner sets `LC_ALL=C`. The UI turns the first into a
  second confirm and the second into a plain-words message.
- **A remote name can contain `/`**: split remote branches with `refs::split_remote` against `Repo::remotes`,
  never at the first slash.
- **Cancel kills `git` only**: on Windows its helpers (`git-remote-https`, `index-pack`) are not in a job
  object and exit on the broken pipe; a cancelled clone may leave a partial folder, which git removes itself
  when it is killed cleanly but not always.

- **Commands that would open an editor** (revert, `--continue`, merge, rebase, `am`) run with `GIT_EDITOR=true`
  (`Repo::no_editor`) so git keeps the message it prepared instead of waiting on an editor that never shows.
- **Conflicts are reported on stdout**, not stderr (`stash pop`, cherry-pick, revert): the UI reads the outcome
  from `Repo::in_progress` or the status (conflicted files) and says it in plain words, never from the text.
- **`rebase --autostash` puts work back unstaged**: dropping a commit with staged work leaves it in the files.
- **A stash is a merge commit** (base, index, and untracked when `-u`): walking it as a graph tip adds git's
  bookkeeping commits, which `log::hide_stash_internals` removes; page skips count what git listed, not what is
  shown.
- **Undo after the app's own undo**: the reflog entries are written as `git-eze undo: ...`, so `reflog::plan`
  counts them and steps over the action each one undid; a `(finish)` rebase entry is undone back to its
  `(start)`.

- **Interactive rebase never opens an editor.** A reword or a squash group's message is an `exec git commit
  --amend --allow-empty --no-verify -q -F '<file>'` line after the commit; squash is written as `fixup` (which
  asks for nothing). `GIT_EDITOR` is called once per reword with nothing that says which commit, so it is not
  used; tests set `GIT_EDITOR=false` to prove it. Continue after a conflict still uses `Repo::no_editor`.
- **`GIT_SEQUENCE_EDITOR` and `exec` lines run through `sh`**: every path in them goes through
  `rebase::sh_path` (forward slashes, single quotes, `'` escaped). Tests copy the binary into a folder with
  spaces and a quote. The todo and message files live in a temp folder kept while the rebase is paused (later
  `exec` lines read it) and removed when it ends.
- **The rebase tests drive the real binary**: `cargo test` builds it because `tests/sequence_editor.rs` exists;
  the unit tests find it through `CARGO_BIN_EXE_git-eze` or by walking up from the test binary. Running only
  `cargo test --bin git-eze` on a clean tree fails those tests with a message saying so.
- **Onto another branch** lists `branch...HEAD --cherry-pick --right-only`, the same commits git's own todo would,
  so commits the branch already has are not picked twice.

- **Ids are not 40 long.** SHA-256 ids are 64 digits and git may add formats; a `len() < 40` check happens to
  pass on 64 but `7..=40` (links) or `[..40]` breaks. Use `oid::is_full_id`, and run the suite once with
  `GIT_EZE_TEST_OBJECT_FORMAT=sha256` after touching a parser. josh (via libgit2) is SHA-1 only.

- **Conflict files are bytes, not strings.** Parse markers on the raw file so CRLF, mixed endings and other
  encodings survive; only the resolved hunks change. The editor shows `\r\n` as `\n`, so a hand edit is mapped
  back with `conflict::apply_edit`, never by writing the editor's text. A file that is not UTF-8 is resolved by
  the buttons only.
- **Markers are exactly `conflict-marker-size` long** (default 7, `check-attr`); git lengthens them when the file
  already contains marker-like lines, and a longer or shorter run is text.
- **During a rebase, ours is the branch being rebased onto** and theirs is the user's commit: name the panes for
  the operation (`ui::tab::conflicts::side_names`), never "ours = mine".
- **`git checkout -m -- <path>`** puts a resolved path back in conflict from the resolve-undo record; its markers
  are labelled `ours` / `theirs`, not the branch names.
- **`git mergetool` waits for the tool**: only offered when `merge.tool` is set, run with `--no-prompt` in
  `Mode::User`; a terminal-only tool has no terminal here and fails or exits at once.

- **`gh pr checks` exits 1 when a check failed (or there are none) and 8 while pending**, with the JSON on
  stdout: `Gh::checks` accepts 0, 1 and 8 and reads empty output as no checks.
- **gh prompts when it can** (which remote, sign-in): every gh call names the repo with `-R` and runs with
  `GH_PROMPT_DISABLED=1`; stdin is null, so a missed case fails instead of hanging.
- **A fake gh on Windows is a `.cmd`**: `>>file echo %VAR%` (prefix redirect), since `echo 1>>file` is read as
  a redirect of stream 1.

- **`--exclude` applies only to the next `--branches` / `--remotes` / `--tags`** and takes the name without
  that option's prefix: `Walk::revs` repeats it before each. HEAD is left out while anything is hidden, or it
  walks a hidden checked-out branch back in.
- **Author and date limits do not rewrite parents**: the graph clears parents for them (a plain list), or lanes
  would stay open forever.
- **`log --follow` takes one path** and only from one starting point; file history walks HEAD. A merge prints
  no name-status entry for the file: the parser carries the name forward.
- **`blame.ignoreRevsFile` set to a missing file is fatal in git**; the app only adds
  `--ignore-revs-file=.git-blame-ignore-revs` when that file exists and the setting is empty.
- **Search cost is the topo-order walk** (~0.65 s on 100k commits without a commit-graph file, more for `-S` /
  `-G`); searches run through `run_streaming` and a newer one cancels the older process.

- **Worktree paths differ in form**: git prints forward slashes, the OS may not, and Windows ignores case:
  compare with `worktree::same_path`, never `==`.
- **A branch is checked out in one worktree only**: look it up in `RepoState::worktrees` before checkout and
  offer to switch there; `worktree::is_held_error` covers a stale list.
- **A worktree inside the work tree is never a change and never staged** (maintainer, 2026-12-22): git lists it
  as an untracked folder and `git add` records it as a broken submodule. `Repo::without_worktrees` drops it from
  every status, `worktree_excludes` keeps folder and whole-tree staging out of it. Another repository's folder
  still shows.
- **`git submodule status` puts a describe part after the path** only when checked out; cut it only then.
- **Local-path submodules need `protocol.file.allow=always`** in tests (git 2.38.1+); tests pass it through
  `GIT_CONFIG_COUNT` on the runner.
- **LFS diffs are pointer text**: `git diff` shows the pointer for LFS files. The real bytes come from the work
  tree, or `cat-file blob` piped into `git lfs smudge -- <path>` (`Repo::lfs_content`). A push refused by
  someone else's lock comes from git-lfs's pre-push hook: never offer "Skip hooks" for it (that skips the LFS
  upload too).
- **LFS tests** run `git lfs install --local` in the temp repo with global config fenced off, and print
  `SKIPPED` when git-lfs is missing. Locks use recorded JSON only: no LFS server.

- **josh push uses the base it last fetched**: push without a `josh fetch` first is refused as non-fast-forward
  once the repository moved on, even in another folder. `Josh::write_back` refreshes staging and runs `josh
  fetch` first (measured with josh r26.12.04).
- **josh refuses a quoted folder name inside `:[...]`** (r26.12.04): a single folder is quoted (`:/"my dir"`), a
  combined view refuses names outside letters, digits, `.`, `_`, `-`, `/` (`FilterError::Unsupported`).
- **josh runs git itself**: its runner copies the git runner's environment (test fences) and puts the configured
  git's folder first on `PATH`.

- **A `!` credential helper runs through `sh`**, on Git for Windows too: quote paths with `rebase::sh_path`;
  an empty `credential.<url>.helper` entry first stops a global helper being asked before ours.
- **A fresh `GH_CONFIG_DIR` can still hand out a token**: gh falls back to the unkeyed `gh:github.com` keyring
  entry (the last account signed in anywhere; gh 2.103.3). The helper is guarded on the folder's `hosts.yml`
  having `github.com:`; keep that guard in any new gh call that must not leak the default account.
- **Object ids are not always 40 hex digits** (recorded 2026-12-15). A `sha256` repository has 64-digit ids, and
  git may add formats later. A parser checks "hex, at least the short length" or reads the length from
  `git rev-parse --show-object-format`, never `len() == 40`; fixtures cover both lengths. Existing checks such as
  `id.len() < 40` in `git::log`, `git::blame` and `git::file_history` accept longer ids; `app::links` caps at 40.
- **`git commit-graph write --reachable` is a safe speed-up**: it only adds a file under `objects/info/` through the
  user's own git (no ref, HEAD or index change), and makes `--topo-order` fast on large repos
  (`Repo::has_commit_graph`, `RepoState::suggest_commit_graph`).
- **The file watcher sees build output.** `start_watch` in `ui::app_state` watches the work tree recursively, so a
  `cargo build` in a watched repo writes thousands of changes into `target/`. A watcher change must drop events for
  gitignored paths (and the `.git` noise git itself makes), or every build keeps refreshing the views (debounced, but still a full re-read each time).

## Adding a git operation (workflow)

1. Find the machine format (`-z`, `--porcelain=v2`, `--format=%x00...`, `--json`). If only human output exists, ask.
2. Capture real output into a fixture and write the pure parser with tests first.
3. Add the typed method on `Repo` (read, `Mode::Background`) or in `git::ops` (write, `Mode::User`), args as a
   vector, paths after `--`.
4. Test it against a `testutil` temp repo.
5. Make it an `async fn` and await it from the UI in `cx.spawn` (reads), `Tab::run_write` (writes) or
   `Tab::run_long` (network: progress banner and Cancel); tests call it with `.wait()` (`git::Wait`).

## Deliberately not done

- No libgit2/gitoxide or GitHub REST client. Providers use `forge::Forge`; Bitbucket Cloud has the explicit HTTPS exception below.
- No direct `.git` writes, ever, including `commit-graph`.

## Bitbucket credential reads (maintainer exception, 2026-12-16)

The Bitbucket Cloud backend alone consumes a saved git credential for one HTTP exchange (see the explicit
exception in `rulebook/network-and-privacy.md`). Use `Runner::credential`, whose stderr is discarded
before logging/errors, with terminal/askpass/GCM interaction disabled. A normal `run_with_input` would retain
helper stderr and can leak diagnostics containing a password. Keep the exact HTTPS origin path when applying
`credential.useHttpPath`: `team/repo` and `team/repo.git` can select different helper records. Account choice
remains git's repo-local username; no app token or credential cache is introduced.
## Stack parent metadata (feature 8)

`git::stack` owns `Repo::{stacks, mark_stack, forget_stack, migrate_stacks}`. Each layer stores
`branch.<name>.stackParent` in local config. Read with `config --local --null --get-regexp`:
records are key + newline + value + NUL, and git lowercases the variable name while preserving
subsection case. Keep branch names with slashes and dots intact. Reject duplicate values, cycles,
missing local refs and a fork above a layer before using the chain. Several independent stacks
may share a base. Validate all legacy links before any write; accept identical links on retry,
refuse a differing link, and keep settings until all writes succeed. Dry runs keep settings too.

The UI caches stacks in `RepoState`; refresh imports legacy settings and reads config in the
awaited refresh. Never read git while rendering a branch menu. Both front ends use the same
typed writes. Git renames/deletes the branch's own config section, but it does not rewrite values
in other branches: `rename_branch` repairs child links. A parent delete is refused until the
stack is forgotten, avoiding dangling links. External edits that leave stale metadata are reported.

Verified against [git-config](https://git-scm.com/docs/git-config) (`--local`, `--null`,
`--get-regexp`) and [git-branch](https://git-scm.com/docs/git-branch) (rename/delete config),
2026-12-16. Temp-repo tests cover migration conflicts, dry runs and rename/delete behavior.

Stack detection uses full `refs/heads/` revisions and `%(refname:strip=2)`, not `:short`:
a tag with the same name can make `:short` print `heads/<name>`. Check ancestry between
layers, allowing the base to have advanced. `merge-base --is-ancestor` exit 1 means
not an ancestor; other errors must be surfaced
([for-each-ref](https://git-scm.com/docs/git-for-each-ref),
[merge-base](https://git-scm.com/docs/git-merge-base), checked 2026-12-16).

A refresh that imports legacy stack settings carries its repository root through completion. If the tab
has opened a different repository in the meantime, discard that result before updating state or clearing
settings. Migration may finish for the original repo; its next read safely retries the identical links.

## Saving a login (`git::saved_login`, 2026-12-22)

- `git credential approve` exits 0 whatever the helper does with it (gh's helper ignores `store`), so `save` reads the
  login back and says `NotKept` when it is not there.
- A name or password with a line break would add fields of its own to the credential text: refused (`BadText`).
- Tests reset the machine's helpers with a local empty `credential.helper`, then add `store --file=` in the temp folder.

## Saved flows (`app::flows`, 0.1.6 phase 19; `decisions/release-flows.md`)

- `file` (strict read and write), `values` (`{version}`), `plan` (what will run), `run` (runs that and nothing else). The
  app and `git-eze-cli flow` both go through `Place::plan` and `run::start`.
- **A new kind of step** needs: `Step`, `Step::git_only` (may a stranger's file hold it?), `read_step` and `check_step`,
  `values::names`, `plan::step`, whose `Facts` must be moved on to how the repository is after it, `command`,
  `run::step` calling the function its button calls, and the words in `ui/strings/flows.rs`.
- `run::start` compares whole plans, so a fact that should stop a changed run belongs in `Planned`.
- A dialog with no field starts on Cancel: UI tests press `ask-ok`, never Enter.
- Not checked before the run: whether a workflow a CI step names can be started, and its values. That would ask the server
  while previewing; the step says so when it is reached.
