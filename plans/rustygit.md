# RustyGit: a desktop Git client in Rust

status: phases 1-3 built on branch `phase/1-skeleton` (2026-12-14), awaiting the maintainer's look before phase 4
(D4: stop after phase 3 to check the GPUI direction). See "Progress" below.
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

**Answer:** GPUI (Zed's GPU-accelerated UI framework). Applied as the single crates.io dependency
`gpui-kit = "1.0"` (longbridge's own crate, published 2026-12-14, which re-exports `gpui` 0.3.0 from crates.io and
`gpui-component` as `gpui_kit::component`). *Corrected during phase 1:* the plan first said git-pinned `gpui` and
called `gpui-kit` a third-party middleman; both were wrong by build day (`gpui` is on crates.io, and `gpui-kit`
is the official longbridge wrapper its examples use). GPUI is pre-1.0, so the version is moved deliberately, in
its own commit, with the app run after. Source: https://github.com/longbridge/gpui-component (checked 2026-12-14).

### D2. Interactive rebase in v1? status: applied

**Answer:** Yes. Applied as phase 8 below and goal 6.

### D3. Which forges? status: applied

**Answer:** GitHub via `gh` only. Applied: no `Forge` trait; `src/github/` calls `gh` directly.

## Progress

| Phase | State | Where |
| --- | --- | --- |
| 1. Skeleton | done | branch `phase/1-skeleton` |
| 2. Open repo + status | done | same branch |
| 3. Commit graph | done | same branch |
| 4-11 | not started | |

What diverged from the plan, for the next agent:
- **Phases 1-3 share one branch and PR** (`phase/1-skeleton`), not one each: they were built in one sitting and
  reviewed together. Phase 4 starts a new branch from it.
- **Toolchain installed on the maintainer's machine** (2026-12-14): rustup (stable 1.100.1, MSVC) via winget, and
  VS 2022 Build Tools with the VC tools workload. `cargo` lives in `~/.cargo/bin` (not yet on PATH in Git Bash:
  `export PATH="$HOME/.cargo/bin:$PATH"`).
- **The graph walks `--branches --remotes --tags HEAD`, not `--all`**: `--all` also walked private refs such as
  T3 Code's `refs/t3/...` checkpoints, filling the graph with unrelated commits. HEAD is dropped and retried when
  unborn (`Repo::log_page`); revisions end with `--` so a file named `HEAD` is never a revision.
- **Commit-graph suggestion**: measured 2026-12-14 on a generated 100k-commit repo with merges: a 1,000-commit page
  takes ~0.65 s without a commit-graph file and ~0.13 s with one. Above 400 ms with no file, the graph shows a
  banner offering `git commit-graph write --reachable` (copy button); the app never runs it.
- **Added at the maintainer's request mid-phase**: a scrollbar on the graph (`ScrollableElement::vertical_scrollbar`)
  and browser-style middle-click autoscroll (`src/ui/autoscroll.rs`: middle-click drops an anchor, distance sets
  speed, middle-click / any click / Escape stops).
- **Lane layout rule**: when a commit's first parent is already awaited in a lane to the right, that lane is pulled
  into the commit's column, so the line that started first keeps the lower lane (`graph::Layout::row`).
- **Tests and temp repos**: the maintainer's home folder is itself a git repo, so a temp dir is "inside a repo".
  Tests that need "not a repo" set `GIT_CEILING_DIRECTORIES` through `Runner::env`.
- **Proof run**: fmt, clippy `-D warnings`, 26 tests green; the app run on this repo and on the 100k repo, checked
  by screenshot: graph and labels match `git log --graph`, watcher picks up a new and a deleted file within 2 s,
  autoscroll and scrollbar work, the banner shows. Screenshots and test input go to the window by `PrintWindow`
  and posted window messages, never the real mouse. **Not yet run**: CI on macOS/Linux (no PR pushed), and
  smooth scrolling feel across 100k rows by hand.

Handover for phase 4 (diffs): diff text arrives via `git diff`/`git show` through `Runner` in `Mode::Background`;
`gpui-kit` has a `syntect` feature and a `component::diff` module worth reading before writing a diff view.
The detail pane is `Workspace::render_detail` in `src/ui/workspace.rs`.

## Review 2026-12-14

A critical read of this plan against the code it will call (git 2.56, gh 2.103 on the maintainer's machine)
found these, all now fixed in the sections named:

1. **Background reads would take `index.lock`.** A plain `git status` refreshes the index and can collide with
   the user's own `git` and retrigger the watcher in a loop. Fixed: `GIT_OPTIONAL_LOCKS=0` (`src/git/`).
2. **Reword through `GIT_EDITOR` could not work reliably**: git calls the editor once per reworded commit with
   nothing that says which commit. Fixed: `exec git commit --amend --file=...` after each `pick` (phase 8).
3. **`GIT_SEQUENCE_EDITOR` is run through `sh`**: an unquoted Windows exe path with spaces breaks. Fixed:
   quoting rule written into phase 8.
4. **Discard missed untracked and newly added files.** Fixed (`src/git/`).
5. **In-progress state by `.git/` path breaks in worktrees.** Fixed: `git rev-parse --git-path`.
6. **Test step used `gh auth logout`**, changing the real login. Fixed: a bad `gh` path in settings.
7. **No build toolchain on the machine** (no Rust, no MSVC build tools). Recorded under Orientation; installing
   them is the first step of phase 1 and the maintainer's to approve.
8. **`--topo-order` first-page cost** on large repos without a commit-graph. Fixed: measured in phase 3; the app
   suggests, never runs, `git commit-graph write`.
9. **Conflict phase named no mechanism.** Fixed (phase 9).

## Orientation

- The repo is empty apart from `README.md` (commit `a05db24`). No Rust code, no CI, no `AGENTS.md` yet.
- Build prerequisites, checked on the maintainer's Windows machine 2026-12-14: `git 2.56.0.windows.2` and
  `gh 2.103.3` (logged in) are present; **`cargo`/`rustc` are not installed, and no Visual Studio C++ build tools
  were found** (`vswhere.exe` absent). GPUI on Windows needs the MSVC Rust toolchain (`rustup`, target
  `x86_64-pc-windows-msvc`) and the VS Build Tools "Desktop development with C++" workload with a Windows SDK.
  macOS needs Xcode (Metal); Linux needs the Vulkan, X11/Wayland and xkbcommon dev packages listed in Zed's
  Linux build docs.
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
  refreshes; user-started network commands allow the credential helper's own GUI prompt. Sets `LC_ALL=C` and passes
  `-c core.quotepath=false` for parsed output. **Every read the app starts on its own (refresh, graph, status)
  runs with `GIT_OPTIONAL_LOCKS=0`**, so it never takes `index.lock` behind the user's terminal `git` and never
  rewrites the index, which would also wake the watcher and loop. Every call is recorded in the command log
  (arguments, exit code, stderr, duration; never the environment).
- Locating the binary: `git` on `PATH`, overridable in settings; minimum version checked at start (`git
  --version`, need 2.35+ for the formats used) with a clear message if older.
- Parsers, one per format, each pure (`&[u8] -> Result<T>`) and unit-tested from captured fixtures: `status.rs`,
  `log.rs`, `refs.rs`, `diff.rs`, `stash.rs`, `blame.rs` (later).
- `ops.rs`: typed operations (`stage_paths`, `apply_patch_cached`, `commit`, `checkout`, `merge`, `rebase`,
  `cherry_pick`, `reset`, `stash_*`, `fetch`, `pull`, `push`) that build arg vectors.
- Trap: paths with spaces, unicode and leading `-`: always pass `--` before paths and use `-z` formats.
- Trap: on Windows, avoid a console window flashing per child (`CREATE_NO_WINDOW` creation flag).
- In-progress state (merge, rebase, cherry-pick, revert, bisect) is found from the files `git rev-parse
  --git-path <name>` points at (`MERGE_HEAD`, `rebase-merge/`, `rebase-apply/`, `CHERRY_PICK_HEAD`,
  `REVERT_HEAD`), never by joining `.git/` by hand, so linked worktrees and `$GIT_DIR` work.
- Discard covers every file state: tracked changes via `git restore --worktree --source=HEAD` (or `git apply -R`
  for hunks), untracked files via `git clean -f -- <path>`, a newly added file via `git rm --cached` then clean.
  Each goes through the confirm dialog.
- Line staging builds a patch with recomputed hunk headers and applies it with `git apply --cached
  --whitespace=nowarn`; a selection that would produce an empty or invalid patch is refused in the UI, not sent.

### `src/graph/` (lane layout)

Pure function from the ordered commit list (hash, parents) to rows of lane assignments and edges. Paged: the
layout keeps active-lane state so the next page continues it. Unit-tested on fixtures (linear, merges, octopus,
many parallel branches, orphan roots). `--topo-order` makes `git` walk the whole history before the first line
on repos without a commit-graph file; the first page is therefore measured on the 100k fixture in phase 3, and if
it is slow the app suggests `git commit-graph write` to the user rather than running it (it writes `.git`).
Rendering: GPUI `uniform_list` (virtualised) for rows, lanes painted with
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
   the todo is fully prepared before starting, then `git rebase -i <base>` runs with `GIT_SEQUENCE_EDITOR` set to
   the app binary in a helper mode (`rustygit --sequence-editor <prepared-todo>`, which copies the prepared todo
   over the file `git` passes and exits). Git runs that value through `sh`, so the exe path is written with
   forward slashes and single-quoted (Windows paths with spaces). **Reword** is not done through `GIT_EDITOR`
   (it is called once per commit with no stable key); instead the todo gets `pick <sha>` followed by
   `exec git commit --amend --file=<msg-file>`, one message file per reworded commit. **Squash/fixup** run with
   `GIT_EDITOR` set to the helper in accept mode (`rustygit --accept-editor`, exits 0 leaving the combined
   message), the message having been edited in the app's list first via the same `exec` amend. Banners for
   `edit` stops and conflicts; continue/skip/abort run with the same environment. Proof:
   temp-repo tests for each action, a mid-rebase conflict, and abort restoring the original HEAD.
9. **Conflicts.** Conflicted file list (`git status` unmerged entries), ours/theirs per file (`git checkout
   --ours|--theirs -- <path>` then `git add`), per hunk by editing conflict markers in the working file, mark
   resolved, continue. Proof: temp-repo tests for each, including a delete/modify conflict.
10. **GitHub via `gh`.** `github/` PR list/view/checkout/create, checks, issues, auth-state panel.
11. **Polish and release.** Keyboard map and help overlay, settings page, themes (light/dark), packaging
    (`cargo dist` or similar) for the 3 OSes. Delete this plan; move durable facts into `AGENTS.md`/skills.

Phases 4 and 6 can run in parallel after 3; 10 can run in parallel any time after 2; 8 needs 7.

## Test steps the maintainer can run

1. `cargo run -- C:\repos\RustyGit`: the window opens on this repo; the graph shows the same commits, labels and
   merges as `git log --graph --oneline --all` in a terminal.
2. Edit `README.md`; within a second it appears as modified. Stage one line, commit; the graph shows the new
   commit and `git log -1` in a terminal agrees.
3. Reorder and squash the last three commits in the interactive rebase view; `git log` in a terminal shows the
   new history; abort mid-way restores the original.
4. In settings, point the `gh` path at a file that does not exist: the PR panel says GitHub is unavailable and
   how to fix it; staging and committing still work. Clear the setting: PRs appear without restarting. (Not
   `gh auth logout`: the test must not change the real login.)
5. Push a branch from the app over SSH or HTTPS: it uses the existing credential setup with no prompt from
   RustyGit itself.
6. Each action above appears in the command log with the exact command; pasting it into a terminal does the
   same thing.
