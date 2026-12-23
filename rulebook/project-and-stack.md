# Project and stack

Written by agents and can be wrong: the maintainer is the authority.

## What it is

- A desktop Git client in Rust on GPUI (via `gpui-kit`), Windows, macOS and Linux. It drives the user's own `git`
  and `gh` (maintainer's direction, 2026-12-14: "use my git and gh CLI", no GitHub login).
- **One Cargo package at the repo root**: a library (`src/lib.rs`, every module) and two programs, the app
  `git-eze` (`src/main.rs`) and the command line `git-eze-cli` (`src/bin/git-eze-cli.rs`, a console program on
  every OS: CLI plan D1, answered 2026-12-15). Doc tests are off (`doctest = false`): doc comments show argument
  vectors, not examples. No workspace split
  until there is a reason. Reason: the maintainer asked for code under `src/`, and one crate keeps the build simple.
- **Git through the `git` CLI only**, not libgit2 or gitoxide. Reason: identical behaviour to the terminal (hooks,
  `includeIf`, LFS, signing, credential helpers, `safe.directory`) and zero credential handling. Revisited only
  with a recorded benchmark.
- **GitHub through `gh` only**, `--json` output; no REST client, no forge trait (maintainer's answer D3,
  2026-12-14).

## Licence and other code

- **MIT licensed, our own code only.** Code under a copyleft licence (AGPL and the like) is read for ideas only,
  never copied or translated. Other clients are a reference for features and workflow, never for look or branding.
  Reason: copying copyleft code would bind this project to its licence.

## Toolchain

- Rust stable via rustup, edition 2024. Windows needs the MSVC toolchain and VS Build Tools ("Desktop development
  with C++"); macOS needs Xcode (Metal); Linux needs the packages listed in `ci/Dockerfile`.
- `git` 2.35 or newer on `PATH`.
- In Git Bash on the maintainer's machine: `export PATH="$HOME/.cargo/bin:$PATH"` (recorded 2026-12-14).

## The gates

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. All three green before a commit
  that claims something works; CI (`.github/workflows/pr-checks.yml`, GitHub's hosted x64 Linux runner)
  runs all three on x86_64 Linux for every pull request, directly on the runner with `Swatinem/rust-cache`, and
  nothing else, so a PR's check is quick (maintainer, 2026-12-16: the Docker gate took 25 minutes cold on a
  hosted runner, whose cache mounts never survive). A pull request that changes only words (Markdown, `docs/`,
  `plans/`, `decisions/`, `issues/`, `rulebook/`, `.claude/`) skips the Rust steps and still passes
  `check` (maintainer, 2026-12-18). Only two workflows exist, and only they start CI (maintainer, 2026-12-16):
  `pr-checks.yml` on a pull request, and `deploy.yml` on a version tag (or the maintainer re-running a tag).
  An agent never starts a run by hand (`gh workflow run`, a re-run, `workflow_dispatch`) on a branch with no
  PR. On a tag, `deploy.yml` runs three jobs per platform, each on its own native runner and all at once: x86_64
  Linux (`ubuntu-latest`), aarch64 Linux (`ubuntu-24.04-arm`), Windows MSVC x86_64 (`windows-latest`) and arm64
  (`windows-11-arm`), and macOS Apple silicon (`macos-latest`). Lint runs clippy `--all-targets -D warnings`, test
  runs `cargo nextest run --no-fail-fast` with the pinned PDFium, build packages the asset
  (`packaging/package.sh`); the release is published only when every job passes (maintainer, 2026-12-16, for going
  public: hosted runners are free for a public repository; separate jobs since 2026-12-22). A change that touches platform
  code runs `docker build -f ci/Dockerfile .` (the Linux gate) locally before its PR. Reason: one gate everywhere
  means a green CI is the same claim as a green local run.
- **aislop scans every pull request** (maintainer's request, 2026-12-17): a second `pr-checks.yml` job runs
  `aislop ci` at a pinned version (Dependabot does not see an `npx` pin: move it by hand, on purpose), with
  telemetry off in `.aislop/config.yml` and the environment. It fails on any finding not in
  `.aislop/ci-baseline.json`; fix the finding, or switch a rule off for named files in the config with the
  reason beside it. Never grow the baseline to pass; `aislop baseline prune` shrinks it as findings are fixed. The cargo gates
  don't catch its commonest finding, a file over 1,100 lines (tests included): run `wc -l` on what grew before pushing,
  and split by topic (`ui/strings/`, `app/repo_view/`).
- **CI builds light, the app runs smooth**: `pr-checks.yml` sets `CARGO_PROFILE_DEV_DEBUG=0` and unoptimised
  dependencies (`--config profile.dev.package."*".opt-level=0`), since CI only lints and tests; the local
  `[profile.dev]` keeps optimised dependencies so a debug app is usable (maintainer, 2026-12-16). PR caches stay
  per branch: nothing runs on `develop` to warm one (maintainer's choice, the same day).
- **Fast inner loop, full gate before the PR** (maintainer, 2026-12-16, to cut minutes off every item): while
  working through a batch, each commit runs `cargo fmt --check`, `cargo clippy --lib --bins -- -D warnings`
  (`--tests` too when test code changed) and only the touched modules' tests (`cargo test --lib <module>`, or
  `cargo nextest run <filter>`). The full three gates (and the Docker CI image for Linux) run on the finished branch
  before its one PR, and must be green. Local speed-ups: `rust-lld` as the MSVC linker (`.cargo/config.toml`),
  `debug = "line-tables-only"` for dev builds (`Cargo.toml`), and `cargo-nextest` (prebuilt, local only; CI keeps
  `cargo test`). Measured 2026-12-16: an incremental test build fell from 29 s to 18 s; the test run (~50 s) is
  bound by a few git-heavy tests that each take about 30 s on Windows.
- **Worktrees share the main checkout's build folder** (maintainer's request, 2026-12-16): in a worktree, set
  `CARGO_TARGET_DIR` to the main checkout's `target/` (Git Bash: `export CARGO_TARGET_DIR=/c/repos/Git-eze/target`)
  before building. Reason: a worktree's own `target/` starts cold, and a GPUI build from nothing takes many minutes;
  cargo's lock on the folder makes concurrent builds wait rather than collide.
- **An agent's app run never touches the user's real settings** (maintainer's request, 2026-12-14, after phase 6
  testing put scratch repos into the real recent list): every agent's app run sets `GIT_EZE_CONFIG_DIR` and
  `GIT_EZE_CACHE_DIR` (and `GIT_EZE_DATA_DIR`, phase 12b: installed tools and folder views) to a throwaway folder
  under the scratchpad, and never reads or writes the OS folders' `Git-eze` folders. All are
  read once at start (`app::settings::{config_dir, cache_dir, data_dir}`).
- **An agent's app run never shows on the maintainer's screen or takes the focus** (maintainer, 2026-12-22). On
  Windows the script that drives the app runs on a desktop of its own (`CreateDesktopW`, then `CreateProcessW` with
  that desktop in `lpDesktop`); `PrintWindow` and posted messages work there. Inside it every program starts with
  no console (`CREATE_NO_WINDOW`; `ProcessStartInfo.CreateNoWindow` in PowerShell), never `Start-Process`: a debug
  build is a console program, and Windows hands a new console to its default terminal app, which opens on the
  user's own desktop whichever desktop asked.
- **A test build never reads the user's folders** (`#[cfg(test)]` in `settings::os_dir`): its tests use `tempfile`
  folders.
- **If testing ever leaks into the maintainer's real Git-eze data** (settings, recent list, avatar cache), the
  leaked entries are removed straight away and the maintainer told; everything else in the file is left as it
  was. Standing answer: always remove (maintainer, 2026-12-14).
- **A UI change is also run and looked at**: screenshots of the real window, sent input by posted window messages
  (never the user's real mouse). Not run means said so.
- Never silence a clippy lint to pass: an `#[allow]` is a last resort, one lint, with its reason beside it, and the
  maintainer approves it.

## Code

- Comments explain the non-obvious why and never point at a `plans/` file.
- LF line endings only (`.gitattributes`, `.editorconfig`); no em dashes or raw control characters in source.
- Clean up fully: removing the last use of a thing removes it (strings, helpers, settings fields).
- Logging through `tracing`; never log a secret or the user's file contents.

## Size and build time (measured 2026-12-22, release 0.1.6)

Clean x86_64 Windows release builds, 10 jobs, on a machine that was also building other work, so the times compare
only roughly; the sizes are exact.

| Build | `git-eze.exe` | `git-eze-cli.exe` | Clean build |
| --- | --- | --- | --- |
| Before: fat LTO, one codegen unit, `opt-level = 3` | 57.6 MB | 12.1 MB | 35 min |
| Only the icons used, licence list packed | 55.8 MB | 12.2 MB | not clean (23 min for our crate and the link) |
| and `s` for most dependencies, 16 units, fat LTO | 52.3 MB | 11.3 MB | 25 min |
| and `s` for our crate, thin LTO (**what ships**) | 47.5 MB | 9.7 MB | 11 min |
| the same with `3` for our crate and `serde_json` | 56.7 MB | 11.8 MB | not clean |

- **What it cost to run**: opening the bench repository, scrolling its graph and a 20,000-line coloured diff took the
  same processor time within the noise of three runs each (which was about 30%). Reading 100,000 commits in one go
  (`git-eze-cli log --limit 100000`) took about a fifth longer, 1.9 s against 1.6 s; the app reads them in pages. A
  crate that shows up in a profile goes in `Cargo.toml`'s `[profile.release.package]` list at `3`.
- **`panic` stays `unwind`**: a view that fails must not end the app and lose a message being typed.
- **`aws-lc-sys` stays**, though it compiles C for two minutes or more: `ring` was tried in its place, and `rustls`
  marks that provider deprecated ("no support for post-quantum algorithms"). Bitbucket credentials go over this
  connection, so its protection is not traded for build time.
- **`windows` is built twice** (our 0.101 beside gpui's 0.62), 41 s of one core: the maintainer chose the latest
  version (`rulebook/dependencies.md`). It ends when gpui moves.
- **Icons are a list** (`ui::app_icons`): a new one in `ui::icons` is added there too, or its test fails.
- **443 crates before and after** (`cargo tree -e normal,build` on Windows): every dependency we name is used, and
  almost all the rest are gpui's.

## Speed (measured 2026-12-17; the plan `performance.md` closed with 0.1.3)

- **Count processes before anything else.** A `git` process costs about 50-120 ms to start on Windows
  (`git version` alone: 120 ms), so a refresh's time is mostly how many processes it starts, not git's work.
  Measure with the app's own log: `RUST_LOG=git_eze::cmd=debug GIT_EZE_LOG_FILE=<file>` records each
  command's milliseconds; `ci/bench.sh` builds the bench repository (100k commits, 5k branches, 20k files,
  1k changed). Opening runs one `rev-parse`; a refresh runs 13 processes (was 22), and its independent reads
  run at the same time (Environmind: graph in about 0.4 s, 5 s in 0.1.2).
- **`git` only, no in-process reader** (maintainer, 2026-12-17, D1 A): gix is revisited only if the numbers
  above stop being enough. **Release builds used fat LTO and one codegen unit** (D2 A)
  until 2026-12-22, when the maintainer asked for smaller programs and much shorter builds: now thin LTO and
  size first (above). **Child processes are
  async** through smol's process crate (D3 A); since 0.1.3 every program call is async (`rulebook/ui.md`).
- **Long lists are virtual**: the graph and the diff use `uniform_list`; the left panel uses `list` with
  `ListState` and splices only the rows that changed (`branches::sync_list`), 28-45 ms down to about 3 ms per
  frame with 5k branches.
- **A view keeps its latest task** and drops it when a newer request replaces it, which kills the stale git
  (`kill_on_drop`): the selected commit's files and the open diff.
- **GPUI's Windows dispatcher can hold finished background work until the next window event**
  (`issues/gpui-windows-foreground-wake.md`): anything that must update on its own (video) is driven by
  `window.request_animation_frame()` from a render, not a timer.
