---
name: git-eze-cli
description: >-
  Use in Git-eze before adding or changing a git-eze-cli command, its flags or its --json output, the control
  channel to the running app (src/control, ui::remote), the keymap's command-line side, or the git-eze Claude
  Code plugin and its generated skill. For the git calls a command makes use git-eze-git-integration; for the
  gate use git-eze-gate-and-structure.
---

last-verified: 2026-12-16

# Git-eze: the command line, the control channel and the plugin

Written by agents and can be wrong: the maintainer is the authority. The rules are `rulebook/cli.md`; this is the
how and why.

## Adding a command

1. **The function first.** The command calls what the app calls. If the logic sits in `src/ui`, move the non-UI
   half down (`src/git`, `src/forge`, `src/josh`, `src/updates`, `src/app`) and make the app call it too.
2. **The table row** in `cli::table::COMMANDS`: `group.verb` id, summary, `destructive(..)`, `repo(..)` or
   `gui(..)`, and the `data` shape in a few words. A new group also needs a `GLOSSARY.md` row (a test).
3. **The parser** in `cli::args`: a variant or subcommand, and its id in `Cmd::id`. A test fails when the parser's
   leaves and the table differ.
4. **The group function** in `cli/groups/<area>.rs` (or `cli/control.rs` for app commands): open with `cx.open()`,
   check revisions with `check_rev` and paths before anything runs, call `cx.confirm(..)` for a destructive one,
   map git errors with `CliError::git` (or `conflict_or` for operations that can stop on conflicts), and build
   `data` with `json!` from the internal type, never the type itself. Add `"dry_run"` to a write's data.
5. **`--dry-run`**: `Runner::dry_run` records writes for git and every provider CLI (`forge::Target::open_with(dry_run)`). josh and downloads cannot be recorded:
   answer the dry run yourself before running anything.
6. **Tests**: `tests/cli.rs` runs the built program against temp repos and throwaway `GIT_EZE_*_DIR`. gh and josh
   are tested inside the crate with `github::fake::FakeGh` (and each provider's fake CLI, e.g. `FakeGlab`) and
   `josh::fake::FakeJosh` through a `*_with` function that takes a ready `&dyn Forge` / `Josh` (the fakes are
   `cfg(test)` and a Windows `.cmd` fake cannot be found as `josh.exe`). Never a real provider. `pr` and `issue`
   open the repository's provider through `forge::Target` (`groups/github.rs` `open_forge`), so they work for
   every backend with change requests; an origin with none is refused as `no_provider`.
7. **Regenerate the skill**: `cargo run --bin git-eze-cli -- skill render plugin/git-eze/skills/git-eze`.
8. **The keymap**: if an app command does the same, point its `keymap::cli` entry at the new words.

## The control channel

- `control::check` parses and refuses (token, version, closed enum, repository paths) on the server's thread;
  `ui::remote` runs the request on the main thread from a 30 ms polling task (as the settings watcher does), and
  the connection waits at most 10 s for the answer. Add a request: the enum variant (kebab-case on the wire), its
  arm in `ui::remote::run`, a CLI command calling `cli::control::send`, and a protocol test. Changing a variant's
  shape bumps `control::PROTOCOL`.
- The endpoint name hashes the user and the data folder. A throwaway `GIT_EZE_DATA_DIR` therefore gets its own
  app, channel and single instance; tests start a headless server with `control::start` on their own data dir.
- The Unix endpoint cannot be compiled on Windows with the whole crate (gpui's Linux deps). Check it alone: a
  scratch crate with `sha2` and `libc` whose `lib.rs` has `pub const PROTOCOL: u32 = 1;` and
  `#[path = ".../src/control/endpoint.rs"] pub mod endpoint;`, then `cargo clippy --target
  x86_64-unknown-linux-gnu -- -D warnings` (after `rustup target add x86_64-unknown-linux-gnu`).

## The plugin

- `claude plugin validate --strict .` (the marketplace) and `claude plugin validate --strict plugin/git-eze`.
- Try an install without touching your own Claude settings: set `CLAUDE_CONFIG_DIR` to a scratch folder, then
  `claude plugin marketplace add <checkout>` and `claude plugin install git-eze@git-eze`.
- The version is only in `plugin.json` (Claude Code pins users to it), equal to `Cargo.toml`'s.
