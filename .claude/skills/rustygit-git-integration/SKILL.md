---
name: rustygit-git-integration
description: >-
  Use in RustyGit before adding or changing any git or gh call, a parser of git output, a typed read on Repo or a
  write in git::ops, the patch builder, the graph lane layout, or a git test; and when debugging "index.lock
  exists", a prompt hanging, a parser failing after a git upgrade, or the graph showing unexpected commits. For
  where code goes and the gate use rustygit-gate-and-structure.
---

last-verified: 2026-12-14

# RustyGit: the git integration

Written by agents and can be wrong: the maintainer is the authority. A living file: the change that makes it wrong
updates it in the same commit. The rules are in `rulebook/git-integration.md`; this skill carries why, the
mechanism map and the traps.

## Why the CLI, not a library

The app runs the user's own `git` and `gh` so it behaves exactly like their terminal: hooks, `includeIf`, LFS,
signing, credential helpers, `safe.directory`, `gh auth`. It holds no credentials at all. The cost is process spawns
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
| No console window flashing on Windows | `Runner::command`: `CREATE_NO_WINDOW` |
| Exit codes that are not failures | `Runner::run_accepting` (e.g. `git diff --no-index` exits 1) |
| Typed reads | `git::repo::Repo` (`status`, `refs`, `log_page`, `commit_files`, `patch`, `git_path`, `github_repo`) |
| Typed writes, all `Mode::User` | `git::ops` (`stage`, `unstage`, `discard`, `apply`, `commit`, `add_to_gitignore`); `git::branch_ops` (checkout, branches, tags, upstream, `fetch_all`, `pull` with `PullMode`, `push_branch`, `clone`) |
| Parsers, pure | `status.rs` (porcelain v2 -z), `log.rs` (`--format` with separators), `refs.rs` (incl. `parse_track`, `split_remote`), `diff.rs` (`diff-tree -z`), `patch.rs` (unified diff) |
| Lane layout, pure | `graph::Layout::row` producing `graph::Row` |
| Test repos | `git::repo::testutil::{init, user_repo, git}` |

## Traps

- **`git status` takes `index.lock`** to refresh stat info unless `GIT_OPTIONAL_LOCKS=0`. Under the file watcher
  that collides with the user's terminal and retriggers the watcher in a loop. A new background read must use
  `Mode::Background`.
- **`--all` walks private refs** (other tools' checkpoint refs). The graph walks `--branches --remotes --tags HEAD`;
  HEAD is dropped and retried when unborn (`Repo::log_page`), and revisions end with `--`.
- **Unstage before the first commit**: `git restore --staged` needs HEAD, so `unstage` uses `git reset -q --`.
- **Untracked files have no diff in the index**: `PatchSource::Untracked` uses `git diff --no-index -- /dev/null
  <path>`, which exits 1 (accepted).
- **Hunk and line staging**: `gpui-kit`'s `DiffFile` does not expose its hunks, so `git::patch` parses the patch
  text again and builds a patch for `git apply --cached` (`ApplyTo`). It refuses: an empty selection, a partial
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

## Adding a git operation (workflow)

1. Find the machine format (`-z`, `--porcelain=v2`, `--format=%x00...`, `--json`). If only human output exists, ask.
2. Capture real output into a fixture and write the pure parser with tests first.
3. Add the typed method on `Repo` (read, `Mode::Background`) or in `git::ops` (write, `Mode::User`), args as a
   vector, paths after `--`.
4. Test it against a `testutil` temp repo.
5. Call it from the UI through `cx.background_spawn` (reads), `Workspace::run_write` (writes) or
   `Workspace::run_long` (network: progress banner and Cancel).

## Deliberately not done

- No libgit2/gitoxide, no GitHub REST client, no forge abstraction (maintainer's answer D3, 2026-12-14).
- No direct `.git` writes, ever, including `commit-graph`.
