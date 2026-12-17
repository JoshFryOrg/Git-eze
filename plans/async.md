# Async all the way: no thread waits on a program or the network

status: in progress on `next/0.1.3` (2026-12-17). Steps A0-A4 done.
branch: `next/0.1.3`, one commit per step.
supersedes: the "Async methodology" part of `performance.md`.

## Why (the maintainer's direction, 2026-12-17)

> "make sure that things like gh cli are lazy loaded where possible, we shouldn't prevent using git whilst we wait
> for gh cli to load, or if GitHub is offline. Same for any other provider."
>
> "We should never be blocking any threads, we should always be async/awaiting"

Asked how far for 0.1.3 (providers only, everything, or the pool fix only), the maintainer chose **everything in
0.1.3**.

## Where it stands

- Every program (`git`, `gh`, `glab`, `tea`, `az`, `josh`, `claude`) is started by `git::runner::Runner`, whose
  `run*` calls block the calling thread until the program exits (315 call sites in 62 files; one async call,
  `run_accepting_async`, used by the diff and commit-file reads).
- The UI runs them inside `cx.background_spawn` (69 sites): GPUI's background pool has about one thread per core,
  so N slow reads stop every other read. A provider that hangs (offline) held threads for its whole timeout.
- Author pictures download with `ureq`, which blocks (4 sites in `src/avatar/`).
- The command line (`git-eze-cli`) is a plain synchronous program; it shares every typed function with the app.

## The design

- **One async core.** `Runner` gains async forms of every `run*` (smol's `process::Command`, `kill_on_drop`), and
  the blocking forms become `smol::block_on` of them, so there is one code path and one log.
- **Typed reads and writes become `async fn`** (`git::repo`, `ops`, `branch_ops`, `history`, the forge backends,
  `josh`, `updates`, `ai::claude`). The `Forge` trait becomes async (native `async fn` in traits; where it is used
  as `dyn Forge` the boxed future form).
- **The app awaits them on the foreground executor** (`cx.spawn`), so a waiting read holds no thread. Only CPU work
  (parsing a large patch, graph layout, `DiffRows::build`) stays on `background_spawn`, where it computes and never
  waits.
- **The refresh's parallel reads** (today `std::thread::scope`) become joined futures.
- **The command line** calls `smol::block_on` once, at its top.
- **Pictures** download through an async HTTP client already in the tree, or `gh api` / `git`-free async I/O;
  chosen in A5 with the dependency rule (`rulebook/dependencies.md`).
- **Tests**: GPUI's UI-test scheduler allows no wakeups from other threads, so UI tests keep a blocking path
  (as `patch_with_context` does today); library tests use `smol::block_on`.

## Steps

- **A0 (done, 289a150):** provider and picture work moved off GPUI's pool onto smol's blocking pool
  (`ui::network`), so a slow provider can no longer stop git. A stopgap that A1-A6 replace.
- **A1 (done):** `Runner` async core; blocking forms wrap it. Tests unchanged and green.
- **A2 (done):** git reads async (`repo.rs`, `status`, refs, log, graph page, stash, diff); the refresh joins futures.
- **A3 (done):** git writes async (`ops`, `branch_ops`, `history`, `rebase`, `conflict`, `stash`, `worktree`,
  `submodule`, `lfs`, `credentials`); `run_write` / `run_long` await.
- **A4 (done):** forges async (`Forge` trait, GitHub, GitLab, Azure DevOps, Gitea, Bitbucket), accounts and sign-in.
  The trait returns boxed futures (`forge::ForgeFuture`), so it stays `dyn Forge`; the views await them on the
  foreground (`cx.spawn`), and `ui::network` is gone. Bitbucket's HTTPS (ureq, no async form) and author pictures
  run on smol's blocking pool through `offload::unblock` (no async TLS client in the tree; no new dependency).
- **A5 (done):** `josh`, `updates`, `ai::claude` (its time limit races a `smol::Timer`), AI context gathering,
  avatars (async download, in A4); the command line awaits the same functions.
- **A6 (done):** `ui::network` removed (A4); program and network work is awaited on the foreground, and each
  `background_spawn` left does CPU or local-disk work, listed with its reason in `ui::background_work`'s test.
- **Checks:** the gates; the app run on Environmind and on a repo whose GitHub remote is unreachable (pulled
  network) with screenshots: git stays usable while the provider read waits; the command line run by hand.

Done with A1-A3: the command line runs on its own 8 MB thread (`cli::main_threaded`), because the whole
command tree built inside the async executor overflowed Windows' 1 MB main stack in a debug build (`schema`).

## Maintainer decisions

None open.
