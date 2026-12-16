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
  that claims something works; CI (`.github/workflows/ci.yml`, `ci/Dockerfile`, the org's one self-hosted
  x64 Linux runner, on pull requests) runs all three on x86_64 Linux, and cross-builds on the same runner: clippy
  `--all-targets -D warnings` for `aarch64-unknown-linux-gnu` (plus a linked `cargo build`) and for
  `x86_64-pc-windows-gnu`. Windows MSVC is gated locally on the maintainer's machine. The MSVC and Apple targets
  cannot be checked from Linux without Microsoft's or Apple's SDKs (the reason and the table: the plan's
  "Platform support"; maintainer's choice "cross-build on your runner", 2026-12-15). Reason: one gate everywhere means a green CI is the same claim as a green
  local run.
- **Fast inner loop, full gate before the PR** (maintainer, 2026-12-16, to cut minutes off every item): while
  working through a batch, each commit runs `cargo fmt --check`, `cargo clippy --lib --bins -- -D warnings`
  (`--tests` too when test code changed) and only the touched modules' tests (`cargo test --lib <module>`, or
  `cargo nextest run <filter>`). The full three gates (and the Docker CI image for Linux) run on the finished branch
  before its one PR, and must be green. Local speed-ups: `rust-lld` as the MSVC linker (`.cargo/config.toml`),
  `debug = "line-tables-only"` for dev builds (`Cargo.toml`), and `cargo-nextest` (prebuilt, local only; CI keeps
  `cargo test`). Measured 2026-12-16: an incremental test build fell from 29 s to 18 s; the test run (~50 s) is
  bound by a few git-heavy tests that each take about 30 s on Windows.
- **An agent's app run never touches the user's real settings** (maintainer's request, 2026-12-14, after phase 6
  testing put scratch repos into the real recent list): every agent's app run sets `GIT_EZE_CONFIG_DIR` and
  `GIT_EZE_CACHE_DIR` (and `GIT_EZE_DATA_DIR`, phase 12b: installed tools and folder views) to a throwaway folder
  under the scratchpad, and never reads or writes the OS folders' `Git-eze` (or old `RustyGit`) folders. All are
  read once at start (`app::settings::{config_dir, cache_dir, data_dir}`). The names before the rename
  (`RUSTYGIT_CONFIG_DIR` and the rest) are still read when the new ones are unset.
- **The rename from RustyGit copies, never moves** (maintainer's plan, 2026-12-15): when an OS folder is the
  default (no override) and the old `RustyGit` folder exists but `Git-eze` does not, `settings::migrate_folder`
  copies it once and the first window shows a one-line notice. Never in a test build (`#[cfg(not(test))]`), so
  `cargo test` cannot read the user's folders; its tests use `tempfile` folders.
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
