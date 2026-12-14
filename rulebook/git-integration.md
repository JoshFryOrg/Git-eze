# Git integration

Written by agents and can be wrong: the maintainer is the authority. Reasoning and traps: the
`rustygit-git-integration` skill.

- **Every command goes through `Runner`** (`src/git/runner.rs`) and is recorded in the `CommandLog`. Never spawn
  `git` or `gh` any other way. Reason: the command log is the product's promise that anything the app did can be
  pasted into a terminal, and one spawn point is where `Mode` is applied.
- **Commands are argument vectors, never shell strings.** User text goes in as an argument or a file
  (`git commit -F <tempfile>`); paths come after `--`; revisions end with `--` so a file named like a ref is never
  read as one. Branch names are checked with `git check-ref-format --branch` before use. Reason: no quoting bugs,
  no injection, identical on every OS.
- **Parse machine formats only**: `-z`, `--porcelain=v2`, `--format` with separators, `gh --json`. Never human
  output. **Each parser is a pure function with fixture tests in its own module** (`status.rs`, `log.rs`,
  `refs.rs`, `diff.rs`, `patch.rs`). Reason: human output changes with locale, colour and version; a format
  change shows up as a failing parser test.
- **Background reads use `Mode::Background`** (`GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`). Only user
  actions use `Mode::User`. Reason: a plain `git status` refreshes the index and takes `index.lock`, colliding with
  the user's own terminal and retriggering the file watcher in a loop (plan review, 2026-12-14).
- **Never write `.git` directly.** The app writes only what the equivalent `git` command writes. In-progress state
  (merge, rebase, cherry-pick) is found with `git rev-parse --git-path` (`Repo::git_path`), never a `.git/` path.
  Reason: `.git` is a file in worktrees and submodules.
- **Destructive actions confirm** (hard reset, discard, delete an unmerged branch); force push is
  `--force-with-lease` only.
- **The graph walks `--branches --remotes --tags HEAD`, not `--all`.** Reason: `--all` also walks private refs
  such as other tools' checkpoint refs, filling the graph with unrelated commits (phase 3, 2026-12-14).
- **The app suggests, never runs, `git commit-graph write`** (measured 2026-12-14: ~0.65 s vs ~0.13 s for a
  1,000-commit page on 100k commits).
- **Tests never touch a real repo**: they use `tempfile` repos built by `git::repo::testutil` (`init`,
  `user_repo`, which fences off system and global config with a fixed identity). Tests needing "not a repo" set
  `GIT_CEILING_DIRECTORIES` through `Runner::env`. Reason: the maintainer's home folder is itself a git repo, and
  their real config (signing, hooks) must not leak into tests.
