---
name: git-eze-gate-and-structure
description: >-
  Use in Git-eze before running or fixing the gate (cargo fmt, clippy, cargo test), when CI fails on Windows,
  macOS or Linux, when adding a module, a crate or a file under src/, when asked "where does this go", or when
  setting up the toolchain on a new machine. For git-layer design use git-eze-git-integration; for views use
  git-eze-ui-and-layout; for CI, cross-builds and releases use git-eze-ci-and-release.
---

last-verified: 2026-12-16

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
- CI on a pull request (`.github/workflows/pr-checks.yml`) runs the same three on Linux, natively with a cargo
  cache; a version tag (`deploy.yml`) runs clippy and nextest on native runners for x86_64 and aarch64 Linux,
  Windows (MSVC) and macOS (Apple silicon) beside the build of each release asset, with no cache. Linux needs the GPUI packages
  `ci/Dockerfile` installs (xkbcommon, wayland, vulkan, xcb, fontconfig, freetype); `docker build -f ci/Dockerfile .`
  runs the Linux gate from a Windows machine. How to prove a CI change before pushing: `git-eze-ci-and-release`.
- **Worktrees share one build folder**: a fresh worktree's own `target/` means a cold GPUI build (many minutes).
  Point it at the main checkout's instead: `export CARGO_TARGET_DIR=/c/repos/Git-eze/target` (Git Bash; the main
  checkout's absolute path) before any cargo command in the worktree. Cargo locks the folder, so two worktrees
  building at once wait for each other rather than corrupt it; a branch switch rebuilds only what changed.
- Platform-specific behaviour is a pure function taking the OS (`&str` from `std::env::consts::OS`, or
  `updates::release::Platform`) rather than `cfg`, so every OS's branch is tested on every host
  (`github::accounts::terminal_launches`, `release::pick_app`).

## What the gate cannot see

- **How the UI looks.** The UI tests lay out and paint the real views and drive them, but paint no image. A UI
  change is run (`cargo run --release -- <throwaway repo>`, with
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
- A view: `src/ui/`; a part of the tab that grows large becomes a child module under `src/ui/tab/`
  sharing the `Tab` struct (as `staging.rs` does).
- A user-visible word: `locales/en/main.ftl`, named in `src/ui/strings.rs`.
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
  suffix, so a search up the ancestors of the test binary for the program's name matched a `target/...` folder of that name
  *directory*, and five rebase tests failed on Linux only, passing on Windows (fixed in `git::rebase` tests'
  `editor_exe`, commit 1c9a3b0, 2026-12-14). Name a path by `std::env::consts::EXE_SUFFIX` and test it on both.
- **After any app run or test session, look at the real settings folder** (the OS config dir's `Git-eze`) to
  confirm nothing leaked; the rule for a leak is in `rulebook/project-and-stack.md`.

## Flows covered end to end, and what still needs a person

Two levels. **Typed-call tests** run the exact functions a view calls, on temp repos. **UI integration tests**
(`src/ui/tab/ui_tests.rs`) open the real window headlessly through `ui::test_harness` (gpui-kit's
`test-support`, a dev-dependency feature only) and drive it with simulated clicks, pointer drags and wheel events.

| Flow | Test | Still needs a person |
| --- | --- | --- |
| New repository inside another repo: refused unless the outer one ignores the folder | `git::branch_ops` `a_new_repository_starts_on_the_chosen_branch_and_can_commit_its_files` | |
| New repository dialog draws (each theme), Create and Cancel labelled, Cancel closes | `ui_tests` `every_screen_draws_in_*` | how the wording reads |
| Remote checkout, local branch diverged: the dialog draws with Check out / Reset labels, Cancel changes nothing | `ui_tests` `every_screen_draws_in_*` | |
| Worktrees view Remove, then the offered branch delete (local, remote, both); main and open worktree refused | `git::branch_ops` `removing_a_worktree_then_its_branch_local_remote_or_both`; CLI in `tests/cli.rs` | |
| Worktree row Remove button: asks, confirm removes the folder, the tab showing it closes, branch delete offered | `ui_tests` `removing_a_worktree_from_its_row_asks_removes_it_and_closes_its_tab` | |
| Graph long history: counted total, placeholder rows, last page loaded at the end | `app::repo_view` `a_long_history_is_counted_shown_as_placeholders_and_paged_in` | |
| Graph long history through the view: wheel to the end, and drag the scrollbar thumb to the bottom; last page loads, last row is a commit | `ui_tests` `scrolling_a_long_graph_to_the_end_loads_and_draws_the_last_commit`, `dragging_the_graph_scrollbar_to_the_bottom_loads_the_last_page` | the feel of a real mouse (OS input) |
| The four themes define every token the app reads, gpui-kit reads the file, WCAG AA | `ui::contrast` `all_four_themes_define_every_token_the_app_reads`, `every_theme_meets_wcag_aa` | |
| Each of the four themes applied, a repo tab and two dialogs laid out and painted without a panic | `ui_tests` `every_screen_draws_in_{git_eze_dark,git_eze_light,midnight,paper}` | the pixels: the test platform paints no image, so colours are seen only in the running app |
| Left panel: slashed branch and tag names as folders, open and closed | `ui_tests` `slashed_branch_names_draw_as_folders_open_and_closed`, `app::name_tree` tests | how deep folders read |
| Left panel filter: words in any order, closed folders and sections searched, no match said, Escape restores | `ui_tests_lists` `typing_above_the_left_panel_filters_branches_and_tags` | how it looks |
| A branch not checked out: catch up, merge offered instead, held elsewhere, push; a tag off the server | `ui_tests_lists` `another_branch_catches_up_from_its_menu`, `another_branch_is_pushed_and_a_tag_leaves_the_server`, `git::other_branch` tests | the menus, seen |
| Tabs: close to the right, reopen the last closed | `ui_tests_lists` `tabs_to_the_right_close_and_the_last_closed_reopens` | |
| Commit message edited in the right panel: click, F2, Escape, typed text kept across selections, staged work left out, why not below a merge | `ui_tests_lists` `a_message_is_edited_in_place`, `an_older_message_opens_and_escape_changes_nothing`; a click against a link and a drag: `ui_tests_select` `a_commit_message_is_selectable_and_its_links_open` | |
| File lists A to Z and Z to A; a fork added beside origin | `ui_tests_lists` `the_file_list_turns_round`, `a_fork_is_added_beside_origin` | a real fork on GitHub |
| Folded rail: an icon opens the panel with only its section | `ui_tests` `a_rail_icon_opens_the_panel_with_only_its_section` | |
| Save view with no name refused | `ui_tests` `a_view_with_an_empty_name_is_not_saved` | the disabled button and its reason, seen |
| Graph search: click focuses the box; non-matches dimmed; Up/Down step; Escape clears | `ui_tests` `clicking_the_search_box_focuses_it`, `a_search_dims_other_rows_and_arrows_step_between_matches` | how the dimming looks in each theme |
| Saved view restores columns (hidden, order, widths) | `ui_tests` `applying_a_view_restores_its_columns` | |
| Right-clicked graph row marked while its menu is open | `ui_tests` `a_right_clicked_row_is_marked_while_its_menu_is_open` | |
| Shortcut sheet grouped by area, searchable | `ui_tests` `the_shortcut_sheet_draws_grouped_and_searchable` | the headings, seen |
| File previews: a changed PNG with both sizes and the compare modes; an 11 MB zip with "Preview anyway" then its list; a binary conflict's two stages; a CSV rendered and back; a video's "Open in player" buttons; a font's letters; a PDF's page strip; pictures freed on close | `ui_tests_previews`; `ui_tests` `a_changed_image_previews_both_sides_and_switches_compare_modes`, `a_large_archive_offers_preview_anyway_then_lists_its_files`, `a_binary_conflict_previews_both_versions`, `a_csv_change_can_be_shown_rendered_as_a_table`, `a_changed_video_offers_the_system_player_for_each_side`; parsers in `app::file_preview` (random-bytes test included; real PDF pages with `GIT_EZE_TEST_PDFIUM`) | the pictures, swipe and onion skin drawn (the test platform paints no image), the system player opening |
| Windows installer screens, logging, PATH option | `tests/installer.rs` (source tables; `msiinfo` steps in `RELEASING.md`) | running the `.msi` on Windows and clicking through (no headless Windows Installer) |

A new end-to-end flow test goes in this table.

### The UI harness and its traps

- `test_harness::open(cx, tabs, theme)` starts the app as `main` does and opens one window; `Harness::with`
  draws a frame then runs code in the window; `settle` is `run_until_parked` plus a frame. Never sleep: git
  reads run on gpui's test executor and finish at `run_until_parked`; timers (watchers, fetch) stay parked
  because test time does not move.
- **Throwaway folders by construction**: in a test build `app::settings::os_dir` returns a temp folder per
  process, so no test can reach the real settings, session or data even without `GIT_EZE_*`. The settings file is
  written before `app_state::init` with no update check (it would call `gh release`) and no author pictures.
  `init` still runs `gh auth status` to list accounts (read-only; fine when gh is absent, as in CI).
- **One window at a time per process**: the app saves its settings (theme included) on any change and merges the
  file back, so parallel `cargo test` threads leaked one test's theme into another. `Harness` holds a static
  mutex for its life. nextest runs each test in its own process anyway.
- **Only observed elements can be found**: kit buttons, inputs and dialogs register their id and label
  (`window.find("ask-ok").label()`); plain `div().id(..)` rows do not, and there is no rendered-text query in
  this gpui-kit. Assert dialog words through button labels and `has_active_dialog`, and the rest through the
  view's state (tests live under `ui::tab`, so they read `Tab`'s private fields).
- **Scrolling the graph**: its rows are not observed, so take positions from the scroll handles:
  `graph_scroll.0.borrow().base_handle.bounds()` for the wheel (`window.dispatch_event(PlatformInput::Scroll(..))`).
  The vertical scrollbar is drawn on the outer area (`graph_h.bounds()`, header included), not the list's: the
  thumb is at its right edge. **Hover before pressing**: the bar takes a press only once a pointer move has told it
  the pointer is over it.
- **A row with no id to click** (graph rows): dispatch `PlatformInput::MouseDown`/`MouseUp` at a point from `graph_scroll` bounds plus `row_height` times the row (`a_right_clicked_row_is_marked_while_its_menu_is_open`).
- **Keys inside a kit `Input`**: GPUI dispatches key bindings before any `on_key_down`/`capture_key_down`, and the `Input` context binds Up, Down and Enter itself. To take a key in a box, bind a command in `"<Parent> > Input"` (the search box's Up/Down, 2026-12-16).
- **A press inside a child that a focusing parent also handles**: GPUI runs mouse-down from the innermost element out, so a parent that calls `window.focus` on press steals the focus back; stop the press in the child (the graph search box, 2026-12-16).
- Opening a dialog from code (`t.new_repo_dialog(window, cx)`) stands in for its menu item; everything after is
  real clicks. Opening one needs its method visible to `ui::tab` (`pub(super)`).
- `ui_tests.rs` uses gpui's raw `px` (window pixels), so it is on `ui::zoom`'s skip list.

## Scripted edits on the maintainer's machine

`python` may resolve to the Windows Store stub and hang in some shells (seen 2026-12-15). For a scripted edit use
`node` (installed) or an explicit interpreter path, never a bare `python`.

## Deliberately not done

- No Bun, Node or npm, and no `.claude/hooks/` yet (open question `decisions/standard-adoption.md` D1).
- No coverage threshold in the gate: not asked for yet.
