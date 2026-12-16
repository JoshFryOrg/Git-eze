---
name: git-eze-gate-and-structure
description: >-
  Use in Git-eze before running or fixing the gate (cargo fmt, clippy, cargo test), when CI fails on Windows,
  macOS or Linux, when adding a module, a crate or a file under src/, when asked "where does this go", or when
  setting up the toolchain on a new machine. For git-layer design use git-eze-git-integration; for views use
  git-eze-ui-and-layout; for CI, cross-builds and releases use git-eze-ci-and-release.
---

last-verified: 2026-12-15

# Git-eze: the gate and the structure

Written by agents and can be wrong: the maintainer is the authority. A living file: the change that makes it wrong
updates it in the same commit. The rules are in `rulebook/project-and-stack.md` and `rulebook/dependencies.md`; this
skill carries the reasoning and the workflow.

## The gate, and how to run it

```sh
export PATH="$HOME/.cargo/bin:$PATH"   # Git Bash on the maintainer's machine
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

- `--all-targets` matters: without it clippy skips the `#[cfg(test)]` modules, where most of the code is fixtures.
- `cargo fmt` (no `--check`) rewrites the whole crate. Run it only as the sole writer; otherwise `rustfmt <file>`.
- `[profile.dev.package."*"] opt-level = 2` in `Cargo.toml` keeps GPUI usable in debug builds; the first build is
  slow (minutes), later ones are incremental.
- CI (`.github/workflows/ci.yml`, on pull requests) runs the same three inside `docker build -f ci/Dockerfile .`
  on the org's x64 Linux runner, then clippy for `aarch64-unknown-linux-gnu` (plus an arm64 link) and
  `x86_64-pc-windows-gnu`. Linux needs the GPUI packages the Dockerfile installs (xkbcommon, wayland, vulkan, xcb,
  fontconfig, freetype), and the arm64 build their `:arm64` twins; a cross-only failure is usually a missing
  `:arm64` package or a `cfg(windows)` path. MSVC is checked locally; macOS nowhere yet (plan's "Platform support").
  Why it is a `docker build` and how to prove a CI change before pushing: `git-eze-ci-and-release`.
- Platform-specific behaviour is a pure function taking the OS (`&str` from `std::env::consts::OS`, or
  `updates::release::Platform`) rather than `cfg`, so every OS's branch is tested on every host
  (`github::accounts::terminal_launches`, `release::pick_app`).

## What the gate cannot see

- **How the UI looks or behaves.** A UI change is run (`cargo run --release -- <throwaway repo>`, with
  `GIT_EZE_CONFIG_DIR`, `GIT_EZE_CACHE_DIR` and `GIT_EZE_DATA_DIR` set to folders under the scratchpad so the maintainer's real
  settings and recent list are never touched) and looked at by
  screenshot. Input is sent by posted window messages, never the user's real mouse. A Ctrl chord needs the app
  thread to see Ctrl down: `AttachThreadInput` to its thread, `SetKeyboardState` with `VK_CONTROL` set, post the
  key messages, then clear the state and detach (this is how the palette was opened, 2026-12-15).
- **Behaviour against a real remote.** Push is covered by a temp-repo test with a bare remote.
- **A `gpui-kit` bump.** It compiles and tests pass, and the window may still render wrongly: run it.

## Structure

One package at the root; modules under `src/` (map in `AGENTS.md`). Where a new thing goes:

- A new git read: a typed method on `git::repo::Repo`; a new write: `git::ops`; a new output format: its own parser
  module in `src/git/` with fixture tests. Never parse in a view.
- Pure logic (layout, formatting, tree building) lives outside `src/ui/` (`src/graph/`, `src/app/`) so it is unit
  tested without a window.
- A view: `src/ui/`; a part of the workspace that grows large becomes a child module under `src/ui/tab/`
  sharing the `Tab` struct (as `staging.rs` does).
- A user-visible word: `src/ui/strings.rs`.
- A command-line command: a row in `cli::table::COMMANDS`, a variant in `cli::args` (same `group.verb` id; a
  test compares the two trees), a function in `cli::groups::<group>` that calls the typed `Repo` method the app
  calls (never a new git call of its own), and a case in `tests/cli.rs` run against the built binary.
  Rules: `rulebook/cli.md`.
- No Cargo workspace split until there is a measured reason (build time). The second program (`git-eze-cli`)
  is a second `[[bin]]` over the same library, not a second crate.

## Tests

- Unit tests sit in `#[cfg(test)] mod tests` beside the code. Git tests build temp repos with
  `git::repo::testutil::{init, user_repo, git}`; `user_repo` fences off system and global git config and fixes the
  identity, so the maintainer's signing or hooks never leak in.
- The maintainer's home folder is itself a git repo, so a temp dir is "inside a repo"; a test that needs "not a
  repo" sets `GIT_CEILING_DIRECTORIES` through `Runner::env`.
- **A test that searches for a built file checks `is_file()`, not `exists()`.** On Linux the binary has no `.exe`
  suffix, so a search up the ancestors of the test binary for `rustygit` matched the `target/.../rustygit`
  *directory*, and five rebase tests failed on Linux only, passing on Windows (fixed in `git::rebase` tests'
  `editor_exe`, commit 1c9a3b0, 2026-12-14). Name a path by `std::env::consts::EXE_SUFFIX` and test it on both.
- **After any app run or test session, look at the real settings folder** (the OS config dir's `Git-eze`) to
  confirm nothing leaked; the rule for a leak is in `rulebook/project-and-stack.md`.

## Flows covered end to end, and what still needs a person

There is no GPUI test harness here (no `TestAppContext`: it needs gpui's `test-support` feature, a dependency
change nobody has made), so flows are tested through the exact typed calls the views make, on temp repos.

| Flow | Test | Still needs a person |
| --- | --- | --- |
| New repository inside another repo: refused unless the outer one ignores the folder | `git::branch_ops` `a_new_repository_starts_on_the_chosen_branch_and_can_commit_its_files` | the dialog's wording |
| Worktrees view Remove, then the offered branch delete (local, remote, both); main and open worktree refused | `git::branch_ops` `removing_a_worktree_then_its_branch_local_remote_or_both`; CLI in `tests/cli.rs` | the confirm dialogs and the tab closing |
| Graph long history: counted total, placeholder rows, last page loaded at the end | `app::repo_view` `a_long_history_is_counted_shown_as_placeholders_and_paged_in` (uses `RepoState::is_placeholder` / `wants_page`, which `Tab` calls) | dragging the real scrollbar thumb |
| The four themes define every token the app reads, gpui-kit reads the file, WCAG AA | `ui::contrast` `all_four_themes_define_every_token_the_app_reads`, `every_theme_meets_wcag_aa` | rendering each theme (no headless window) |
| Windows installer screens, logging, PATH option | `tests/installer.rs` (source tables; `msiinfo` steps in `RELEASING.md`) | running the `.msi` on Windows and clicking through |

A new end-to-end flow test goes in this table.

## Scripted edits on the maintainer's machine

`python` may resolve to the Windows Store stub and hang in some shells (seen 2026-12-15). For a scripted edit use
`node` (installed) or an explicit interpreter path, never a bare `python`.

## Deliberately not done

- No Bun, Node or npm, and no `.claude/hooks/` yet (open question `decisions/standard-adoption.md` D1).
- No coverage threshold in the gate: not asked for yet.
