# RustyGit: a desktop Git client in Rust

status: ready to build; no open decisions. Next: phase 1.
branch: one branch per phase, `phase/<n>-<name>`, PR into `main`.
supersedes: nothing.

## Why (the maintainer's direction)

> "A rust implementation of the reference client. The main difference to the reference client is I don't want to need to login with
> GitHub, instead it should use my git and gh CLI."

So: a fast, native, graphical Git client with the everyday features of a full-featured desktop tool (commit graph,
staging, branches, merge/rebase, stashes, conflicts, pull requests), but **no accounts, no OAuth, no tokens held
by the app**. Every Git operation runs the user's own `git`; every GitHub operation runs the user's own `gh`.
Whatever `git config`, credential helper, SSH agent, signing key, hooks and `gh auth` already do on this machine,
RustyGit does too, with nothing to set up.

It is its own product: its own name, layout, colours and icons. It takes the *kind* of features such clients
have, not any product's branding or visual design.

The positive case for shelling out rather than linking a Git library: identical behaviour to the terminal
(hooks, `includeIf`, LFS, signing, credential helpers, `safe.directory`), zero credential handling in our code,
and anything the app does can be reproduced by pasting the command it logged. The counter-weight: process spawn
cost and output parsing. The plan keeps that in check by batching reads (one `git log` for the whole graph page,
one `git status --porcelain=v2 -z` per refresh) and parsing only machine formats (`-z`, `--porcelain=v2`,
`--format` with NUL separators, `gh --json`), never human output.

## Goals

1. Open any local repository (picker, recent list, or `rustygit <path>`) and show its commit graph: lanes,
   branch/tag/remote labels, HEAD, stashes; scrolls smoothly through 100k+ commits (paged loading).
2. Show working-tree changes; stage/unstage/discard whole files, hunks and lines; write and amend commits.
3. Diffs: unified and side-by-side, with syntax highlighting, for working tree, index and any commit.
4. Branches and tags: create, checkout, rename, delete, push, track; fetch/pull/push with progress shown.
5. Merge, rebase, cherry-pick, revert, reset (soft/mixed/hard with confirmation).
6. Interactive rebase: reorder, squash, fixup, reword, edit, drop commits in a list; pause on `edit` and
   conflicts, then continue/skip/abort.
7. Stash: save (with message, include untracked), apply, pop, drop, view.
8. Conflicts: list conflicted files, take ours/theirs per file or hunk, mark resolved, continue/abort.
9. GitHub via `gh` only: list/view/check out/create PRs, see checks and review state; list issues. If `gh`
   is missing or not authenticated, GitHub panels say so and how to fix it (`gh auth login`); everything else
   works.
10. Every command the app runs is shown in a command log panel, copyable, with its exit code and stderr.
11. Runs on Windows, macOS and Linux. Out of scope for v1: anything listed under "Out of scope".

## Decisions (made)

- **No login, ever.** The app stores no tokens and makes no network calls of its own. Network happens only
  inside `git` and `gh` child processes.
- **Git through the `git` CLI only**, not libgit2 or gitoxide, for the reasons above. Reads may be revisited
  only with a measured reason (a recorded benchmark), as a later decision.
- **GitHub through the `gh` CLI only**, using `--json` output. No GitHub REST client in our code.
- **Code lives under `src/`**, as asked. One Cargo package at the repo root (`Cargo.toml`, `src/main.rs`),
  modules below `src/`. A workspace split is not done until there is a reason.
- **Commands are argument vectors, never shell strings.** `std::process::Command` with args; user text (commit
  messages, branch names) goes in as an argument or via a temp file (`git commit -F`), never interpolated.
  Branch names are checked with `git check-ref-format --branch` before use.
- **Destructive actions confirm** (hard reset, discard, force push uses `--force-with-lease` only, delete
  unmerged branch).
- **Long operations never block the UI**: every command runs on a worker; the UI shows progress and can cancel
  (kill the child) where Git allows.

## Maintainer decisions (answered 2026-12-14)

### D1. Which GUI toolkit? status: applied

**Answer:** GPUI (Zed's GPU-accelerated UI framework). Applied as: `gpui` from the Zed repository as a git
dependency pinned to a commit `rev`, plus `gpui-component` (longbridge, 60+ desktop widgets: virtual lists,
docks, inputs, themes) also pinned by `rev`, since its README installs both from git. Third-party crates.io
repackagings (`gpui-box`, `gpui-kit`, `gpui-x`) were seen and not chosen: they lag upstream and add a middleman.
GPUI is pre-1.0, so the pin is moved deliberately, in its own commit, with the app built and run after.
Sources (checked 2026-12-14): https://github.com/longbridge/gpui-component, https://docs.rs/crate/gpui-component/0.5.1

### D2. Interactive rebase in v1? status: applied

**Answer:** Yes. Applied as phase 8 below and goal 6.

### D3. Which forges? status: applied

**Answer:** GitHub via `gh` only. Applied: no `Forge` trait; `src/github/` calls `gh` directly.

## Orientation

- The repo is empty apart from `README.md` (commit `a05db24`). No Rust code, no CI, no `AGENTS.md` yet.
- Machine formats to rely on (stable, documented in `git help`): `git status --porcelain=v2 -z --branch`,
  `git log --format=<NUL-separated fields> --topo-order` with `%H %P %an %ae %at %s %D`, `git for-each-ref
  --format`, `git diff --patch -z`/`--numstat`, `git stash list --format`, progress on stderr with `--progress`.
- `gh` exposes `gh pr list|view|checkout|create --json ...`, `gh pr checks --json`, `gh issue list --json`,
  `gh auth status` (exit code tells authenticated or not), `gh repo view --json`.
- Applying a hunk or line selection: build a patch and run `git apply --cached` (stage) or `git apply --cached
  -R` (unstage) or `git apply -R` (discard), patch fed on stdin.

## In and out of scope

In: everything in Goals.

Out of scope for v1, with reasons:
- Embedded terminal, built-in text editor beyond the commit message box: the user has their own.
- Submodule management beyond showing them: rare, and `git` handles them through normal commands.
- Git LFS UI: LFS works transparently via `git`; no dedicated panel.
- Accounts, cloud sync, team features, telemetry: against the core direction.
- Non-GitHub forges (GitLab etc.): maintainer chose `gh` only (D3).
- Auto-update: distribution comes later.

## Components

All under `src/`. Each section: what it does, its contract, its traps.

### `src/main.rs`, `src/app/` (shell)

Starts a GPUI `Application` and opens the main window (D1), parses the CLI path argument, owns `AppState` (open repos as tabs, settings,
recent repos). Settings and the recent list live in the OS config dir (`directories` crate) as TOML; nothing
secret is stored. Logging via `tracing` to a rotating file in the OS data dir.

### `src/git/` (Git runner and parsers)

- `runner.rs`: `GitRunner { repo: PathBuf, git: PathBuf }`, `run(args) -> Result<Output, GitError>`, and
  `run_streaming(args, on_progress)` for fetch/push/pull/clone. Sets `GIT_TERMINAL_PROMPT=0` only for background
  refreshes; user-started network commands allow the credential helper's own GUI prompt. Sets `LC_ALL=C` for
  parsed output. Every call is recorded in the command log.
- Locating the binary: `git` on `PATH`, overridable in settings; minimum version checked at start (`git
  --version`, need 2.35+ for the formats used) with a clear message if older.
- Parsers, one per format, each pure (`&[u8] -> Result<T>`) and unit-tested from captured fixtures: `status.rs`,
  `log.rs`, `refs.rs`, `diff.rs`, `stash.rs`, `blame.rs` (later).
- `ops.rs`: typed operations (`stage_paths`, `apply_patch_cached`, `commit`, `checkout`, `merge`, `rebase`,
  `cherry_pick`, `reset`, `stash_*`, `fetch`, `pull`, `push`) that build arg vectors.
- Trap: paths with spaces, unicode and leading `-`: always pass `--` before paths and use `-z` formats.
- Trap: on Windows, avoid a console window flashing per child (`CREATE_NO_WINDOW` creation flag).

### `src/graph/` (lane layout)

Pure function from the ordered commit list (hash, parents) to rows of lane assignments and edges. Paged: the
layout keeps active-lane state so the next page continues it. Unit-tested on fixtures (linear, merges, octopus,
many parallel branches, orphan roots). Rendering: GPUI `uniform_list` (virtualised) for rows, lanes painted with
GPUI paths in each row's `canvas`; only visible rows are drawn.

### `src/github/` (GitHub via `gh`)

`GhCli` with `prs()`, `pr(n)`, `checkout_pr(n)`, `create_pr(...)`, `checks(n)`, `issues()`. It runs `gh` in the repo dir with `--json` and parses with `serde`. `gh auth status` decides the panel state:
missing binary, not logged in, or ready. No token is ever read from `gh`.

### `src/watch/` (refresh)

`notify` watcher on the working tree and `.git` (HEAD, refs, index), debounced (~200 ms), triggers a status
refresh; ignores changes the app itself is making. Manual refresh too (F5).

### `src/ui/` (views)

Panels: repo tabs, left sidebar (branches, remotes, tags, stashes, PRs), centre graph, right detail pane
(commit details or working-tree staging), bottom diff and command log. Keyboard: every action reachable
without a mouse; focus visible; shortcuts listed in a help overlay. Built from `gpui-component` widgets (dock, tree, virtual list, input, dialog) with GPUI `Action`s bound to
keys. Text sizes follow the OS scale factor.
Words are in one place (`src/ui/strings.rs`) so translation can be added later; English only in v1.

## Cross-cut

- **Contracts:** none external yet; the app's only consumers are `git` and `gh` CLIs, whose machine formats we
  pin by tests on captured fixtures. A newer `git` changing a format shows up as a parser test failure.
- **Secrets:** none pass through the app. Credentials stay in git's helpers and `gh`'s store.
- **Existing state:** the app writes only what the equivalent `git` command writes, plus its own config file.
  It never writes `.git` directly.
- **Docs:** phase 1 adds `AGENTS.md` (index, gates), `CLAUDE.md` (`@AGENTS.md`), a `README.md` with build and run.
- **Proof:** `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` (parsers, graph layout, ops
  against throwaway repos made with `git init` in a temp dir: never the user's real repos), plus CI on
  Windows/macOS/Linux. UI behaviour is confirmed by running the app.

## Phases

Each phase is commit-sized, its own branch and PR. Gate for all: fmt, clippy, tests green on CI.

1. **Skeleton.** `Cargo.toml` with `gpui` and `gpui-component` pinned by git `rev`, `src/main.rs` opening an
   empty GPUI window; CI installs the Linux deps GPUI needs (Vulkan/X11/Wayland headers); `src/git/runner.rs` with version
   check; command log panel; `AGENTS.md`, `CLAUDE.md`, CI workflow (3 OSes). Proof: window opens; log shows
   `git --version`.
2. **Open repo + status.** Repo picker, recent list, CLI arg; `status.rs` parser; file list of changes;
   watcher refresh. Proof: parser fixtures incl. renames, unicode, conflicts; temp-repo test.
3. **Commit graph.** `log.rs`, `refs.rs`, `graph/` layout, paged virtual list, labels, commit detail pane.
   Proof: layout fixtures; scroll test on a 100k-commit generated repo stays responsive (record the timing and
   date).
4. **Diffs.** `diff.rs`, unified and split views, syntax highlighting (`syntect`), file and commit diffs.
5. **Staging and committing.** Stage/unstage/discard file, hunk, line via `git apply`; commit, amend, sign-off
   follows user config. Proof: temp-repo tests for each, including CRLF files.
6. **Branches, tags, remotes.** Create/checkout/rename/delete, fetch/pull/push with streamed progress and
   cancel; `--force-with-lease` only.
7. **Merge, rebase, cherry-pick, revert, reset, stash.** With in-progress state banners (merge/rebase in
   progress, continue/abort).
8. **Interactive rebase.** Todo list editor (reorder by drag or keys, pick/squash/fixup/reword/edit/drop);
   started with `GIT_SEQUENCE_EDITOR` set to `rustygit --write-todo <file>` (the app binary writes the prepared
   todo and exits), reword via `GIT_EDITOR` the same way; banners for `edit` stops and conflicts. Proof:
   temp-repo tests for each action, a mid-rebase conflict, and abort restoring the original HEAD.
9. **Conflicts.** Conflicted file list, ours/theirs per file and hunk, mark resolved, continue.
10. **GitHub via `gh`.** `github/` PR list/view/checkout/create, checks, issues, auth-state panel.
11. **Polish and release.** Keyboard map and help overlay, settings page, themes (light/dark), packaging
    (`cargo dist` or similar) for the 3 OSes. Delete this plan; move durable facts into `AGENTS.md`/skills.

Phases 4 and 6 can run in parallel after 3; 10 can run in parallel any time after 2; 8 needs 7.

## Test steps the maintainer can run

1. `cargo run -- C:\repos\RustyGit`: the window opens on this repo; the graph shows `a05db24` with `main`.
2. Edit `README.md`; within a second it appears as modified. Stage one line, commit; the graph shows the new
   commit and `git log -1` in a terminal agrees.
3. Reorder and squash the last three commits in the interactive rebase view; `git log` in a terminal shows the
   new history; abort mid-way restores the original.
4. Run `gh auth logout` (or rename `gh`): the PR panel says GitHub is unavailable and how to fix it; staging and
   committing still work. `gh auth login` again: PRs appear without restarting.
5. Push a branch from the app over SSH or HTTPS: it uses the existing credential setup with no prompt from
   RustyGit itself.
6. Each action above appears in the command log with the exact command; pasting it into a terminal does the
   same thing.
