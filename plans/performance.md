# Speed: measure, then make the app faster

status: in progress on `next/0.1.3` (2026-12-17). D1-D3 answered (A, A, A). P1-P4 built; P5 next.
branch: `next/0.1.3`, one commit per phase.
supersedes: nothing.

## Why (the maintainer's direction)

> "Please also consider how we can speed up the app ... smol, gix, gpui. And also make sure we're using the latest
> optimisations and things like the latest async methodology."

Another Rust client on GPUI reads the repository in-process through gix (gitoxide) and runs its work on smol.
This app runs the user's `git` for everything (`rulebook/project-and-stack.md`: "Git through the `git` CLI only
... Revisited only with a recorded benchmark"). So this plan measures first and changes the git rule only on your
answer (D1).

## Where the time goes today (read from the code, not yet measured)

- **One process per read.** Every read goes through `Runner::run`, which spawns `git` (`src/git/runner.rs:183`).
  On Windows a process start costs about 10-30 ms, so a refresh that runs status, refs, log and stash lists pays it
  several times.
- **A thread per pipe.** Calls that feed stdin or stream output start one to three OS threads each
  (`runner.rs:189, 282, 286, 377`). That is correct but heavy. It is also blocking I/O inside
  `cx.background_spawn` (78 call sites), so each running read holds one executor thread.
- **No cancelling.** A read that is no longer needed (the user moved to another commit, or a newer refresh started)
  still runs to the end.
- **The release build is untuned.** `Cargo.toml` has no `[profile.release]`: no LTO, 16 codegen units.

## Measured (2026-12-17, Windows 11, `ci/bench.sh`: 100k commits, 5k packed branches, 20k files, 1k changed)

- **A git process costs about 50-120 ms to start here** (`git version` alone: 120 ms best of five). So the
  number of processes, not git's own work, sets most of a refresh's time.
- **Before:** opening a repository ran 3 `git rev-parse`; one refresh ran 22 git processes, 9 of them
  `rev-parse --git-path <one file>` and 4 remote reads (`git remote`, the URL read twice, `remote get-url`).
- **After P3:** opening runs 1; a refresh runs 13 (`--git-path` for all eight places in one call, the remotes and
  `insteadOf` rewrites in one config read). Counted from the app's own log
  (`RUST_LOG=git_eze::cmd=debug GIT_EZE_LOG_FILE=...`, which now records each command's milliseconds).
- **git's own costs on this repo:** `log --topo-order` 660-780 ms without git's commit-graph cache and 130 ms
  with it (the app already offers to write it for slow repositories); `for-each-ref` with `%(upstream)` and
  `%(upstream:track)` 500 ms of its 970 ms over 5k branches; 5k *loose* branch files cost git 1.3 s to list.
- **Fat LTO (P2):** no change measurable through the command line, whose time is git's; it remains for the
  app's own work (layout, rendering), which has no command-line measure yet.

- **P4:** the selected commit's file list and the open diff are read through `Runner::run_accepting_async`
  (smol's process, `kill_on_drop`); each view keeps its latest task, so a newer selection drops the older one
  and kills its git. Under GPUI's UI-test scheduler the same reads run blocking (no foreign-thread wakeups
  allowed there). Found while checking it: after a flood of key presses, GPUI's Windows dispatcher can hold
  finished work until the next window event (`issues/gpui-windows-foreground-wake.md`, not caused by this).

## Phases

- **P1. Measure (no behaviour change).** Add a `--timings` log on `Runner` (spawn to exit, per command) and a
  bench repo script: 100k commits, 5k refs, 20k files. Record, on Windows and Linux: cold open, warm refresh,
  scrolling 10k graph rows, opening a commit, and status with 1k changed files. The numbers go in this plan. Every
  later phase is judged against them.
- **P2. The release profile.** `lto = "fat"`, `codegen-units = 1`, `opt-level = 3`, `panic` left as unwind (the UI
  recovers from a failed view). This only makes the build slower (D2). Measured with P1's set.
- **P3. Fewer processes.**
  - One long-lived `git cat-file --batch` per repository for blob and commit reads. Previews already use the
    format (`src/git/blob.rs`).
  - One `for-each-ref` for every ref list a refresh needs.
  - Status and ref reads merged where `git status --porcelain=v2 --branch` already answers both.
  - Still the user's `git`, through `Runner`, logged.
- **P4. Async I/O and cancelling.**
  - Run child processes on GPUI's executor with async pipes (`smol::process`, the crate GPUI's own executor family
    uses; vetted first), not a thread per pipe.
  - Each view keeps its `Task` and drops it on a newer request, which kills the child (`kill_on_drop`).
  - No tokio: GPUI brings its own executor, and a second runtime would only add threads.
- **P5. GPUI's own patterns, checked.** Every long list uses `uniform_list` or `list` with measured rows. No
  `cx.notify()` from a background loop without a change. No re-reads on every render. Images are decoded once and
  cached. This is mostly a review; changes only where P1 shows a cost.
- **P6. In-process reads (only if D1 says so).** gix for the hot read-only paths that P1 shows to be slow (log
  walk, ref list, tree diff for the graph). Every write, every network call and anything with hooks, credentials,
  LFS or signing stays on `git`.

## Maintainer decisions

### D1. Should Git-eze read repositories in-process with gix, as well as through `git`?

status: answered

**Evidence:**
- `rulebook/project-and-stack.md` rules out libgit2 and gitoxide for identical behaviour to the terminal. It
  allows revisiting with a recorded benchmark.
- gix is pure Rust, MIT or Apache-2.0, and is used by cargo itself.

- **A. Measure first, keep `git` only unless P1 shows a cost that P3/P4 can't fix (recommended).**
  Example: if fewer processes bring a refresh under 100 ms, nothing changes.
  Drawback: the biggest repositories may stay slower than an in-process reader.
- **B. gix for read-only hot paths now; `git` for every write.**
  Example: the graph's log walk reads packfiles directly, with no process start.
  Drawback: two implementations of "what is in the repo". They can disagree on edge cases (`includeIf`, partial
  clones, `safe.directory`), and the build gains about 200 crates.
- **C. Keep `git` only, permanently.**
  Example: the rule stays as written. Drawback: process start cost stays as the floor.

**Recommendation:** A, because P3 and P4 remove most process starts without a second reader, and the benchmark says
whether B is worth its cost.

**Answer:** A, measure first; keep `git` only unless the numbers say otherwise (maintainer, 2026-12-17).

### D2. Should release builds use full link-time optimisation?

status: answered

**Evidence:** `Cargo.toml` has no `[profile.release]`. Fat LTO with one codegen unit usually gives 10-20% faster
code and a smaller binary, at several times the release build time.

- **A. Fat LTO, one codegen unit, for release builds only (recommended).** Example: the tag build takes longer;
  everyday debug builds are unchanged. Drawback: each deploy job runs several minutes longer.
- **B. Thin LTO.** Example: most of the gain, less build time. Drawback: a smaller speed-up.
- **C. Leave it.** Drawback: free speed left unused.

**Recommendation:** A, because it costs nothing at run time and only the tag build pays.

**Answer:** A, fat LTO and one codegen unit for release builds (maintainer, 2026-12-17).

### D3. May the app add `smol`'s process crate for async child processes?

status: answered

**Evidence:** Today a thread is started per pipe (`src/git/runner.rs`). GPUI runs its own executor; the async
process crates from the smol family (`async-process`) work on any executor.

- **A. Add `async-process` (via `smol`), vetted (recommended).** Example: a cancelled read kills its `git` at once,
  and no thread waits on a pipe. Drawback: one new dependency family to vet and keep updated.
- **B. Keep threads; add cancelling only.** Example: kill the child from the dropped task through a handle.
  Drawback: threads still per pipe.

**Recommendation:** A, because it is the standard way to run child processes on GPUI's kind of executor and removes
the per-pipe threads.

**Answer:** A, add `async-process`, vetted (maintainer, 2026-12-17).
