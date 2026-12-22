---
area: project-and-stack
---

# Speed: measure, then make the app faster

The maintainer's request of 2026-12-17 ("speed up the app ... smol, gix, gpui"). What was measured and the rules
that came out of it are in `rulebook/project-and-stack.md`, "Speed". The plan closed with 0.1.3.

## Decisions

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

**Answer:** A, fat LTO and one codegen unit for release builds (maintainer, 2026-12-17). Replaced on 2026-12-22 by
thin LTO and size first, on the maintainer's request for small programs and much shorter builds: 57.6 MB to 47.5 MB
and 35 to 11 minutes, measured (`rulebook/project-and-stack.md`, "Size and build time").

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
