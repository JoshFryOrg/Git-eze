# RustyGit: agent guide

A desktop Git client in Rust (GPUI via `gpui-kit`). Written by agents and can be wrong: the maintainer is the
authority. Work in flight: [plans/rustygit.md](plans/rustygit.md); tracking per the gitignored `PROJECT.md`.

## Non-negotiables

- **No login, no tokens, no network of our own.** Git work runs the user's `git`; GitHub work runs the user's
  `gh`. Nothing reads or stores a credential.
- **Commands are argument vectors**, never shell strings. User text goes in as an argument or a file
  (`git commit -F`); paths come after `--`.
- **Parse machine formats only** (`-z`, `--porcelain=v2`, `--format` with separators, `gh --json`). Each parser is
  a pure function with fixture tests in its own module.
- **Background reads use `Mode::Background`** (`GIT_OPTIONAL_LOCKS=0`, no prompts) so the app never takes
  `index.lock` behind the user's terminal. Only user actions use `Mode::User`.
- **Every command is logged** through `Runner` into the `CommandLog`. Never spawn `git`/`gh` any other way.
- **Never write `.git` directly**, and in-progress state is found with `git rev-parse --git-path`.
- **Tests never touch a real repo**: they use `tempfile` repos built by `git::repo::testutil`.
- **No blocking work on the UI thread**: git calls run in `cx.background_spawn`.

## Map

| Path | What |
| --- | --- |
| `src/main.rs` | Starts GPUI, opens the window. |
| `src/git/` | `runner.rs` (spawning, log), one parser per format (`status.rs`, `log.rs`, `refs.rs`), `repo.rs` (typed reads). |
| `src/graph/` | Pure lane layout, paged. |
| `src/app/` | Settings (TOML in the OS config dir), per-repo state, time formatting. |
| `src/ui/` | Views. All user-visible words in `ui/strings.rs`. |

## Gates

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. CI runs them on Windows, macOS
and Linux. UI changes are also run and looked at.

## GPUI

`gpui-kit` 1.0 (longbridge) is the single UI dependency: it re-exports `gpui` and `gpui-component` (as
`gpui_kit::component`). GPUI is pre-1.0; move the version on purpose, in its own commit, and run the app after.
Components and examples: https://github.com/longbridge/gpui-component (checked 2026-12-14).
