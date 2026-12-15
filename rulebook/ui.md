# UI

Written by agents and can be wrong: the maintainer is the authority. Patterns and traps: the
`rustygit-ui-and-layout` skill.

- **GPUI through `gpui-kit` only** (`gpui_kit::component` for widgets). Use a `gpui-kit` component before writing
  one. Reason: one UI dependency, moved on purpose (see `rulebook/dependencies.md`).
- **No blocking work on the UI thread**: every git or network call runs in `cx.background_spawn`; writes go
  through `Workspace::run_write`, confirmations through `Workspace::confirm`. Reason: a slow repo or network must
  never freeze the window.
- **All user-visible words live in `src/ui/strings.rs`.** English only for now; one catalog so translation can be
  added later. Reason: the standard's i18n bar, adapted to a desktop app.
- **Dark theme by default; Light, Midnight, Paper and follow-the-system available** (`ThemeChoice`), maintainer's
  direction 2026-12-14, themes added 2026-12-15. The themes are `assets/themes/rustygit.json`, written by
  `assets/themes/generate.py`, which refuses text under 4.5:1 and lane colours under 3:1; fonts and interface scale come from settings
  through `ui::app_state::apply_appearance`. Colours come from the `Theme` (`cx.theme()`), never a literal colour in a view, so both
  themes work.
- **Familiar layout** (maintainer's direction, 2026-12-14): things sit where a long-time user of the reference
  client reaches for them (left panel sections, centre graph with a work-in-progress row, right panel for the
  selected commit or working tree, toolbar across the top, right-click menus), with the app's own name, colours,
  icons and artwork. Nothing is copied.
- **Simple and usable** (maintainer's direction, 2026-12-14): every action where a user expects it (right-click,
  toolbar, shortcut); one confirm for anything destructive, naming the thing; errors in plain words (git's own
  stderr in the error banner) with the next step offered; no settings needed for common work; progress with
  Cancel for anything slow (`Workspace::run_long`). Each phase's proof runs the action cold, without docs.
- **Nothing overflows its column** (maintainer's request, 2026-12-14): graph columns, left panel rows, file
  lists, detail pane, toolbar labels. Every text cell clips with an ellipsis (`ui::labels::clip`) and shows its
  full value in a tooltip. Recipe in the `rustygit-ui-and-layout` skill.
- **Ref labels** follow the familiar pattern: one label per commit (HEAD's branch, then local, remote, tags) with
  "+N", expanded in place on hover; where a ref exists is shown by icons (laptop for local, the remote's picture or
  initial, tag icon, a crossed cloud for a tag the remote lacks). Logic in `app::ref_labels`.
- **Consistency**: the same job uses the same component, word and behaviour everywhere; a pattern used twice
  becomes one shared function.
- **Keyboard**: every action reachable without a mouse. **Every command lives in one table,
  `ui::keymap::commands`**, which binds its keys and fills the command palette and the shortcut sheet; a test
  refuses a key bound twice in one context. Reason: three lists drift apart (phase 13).
- **Settings and windows are shared**: a settings change goes through `app_state::update_settings` (saved
  write-then-rename, applied in every window); new settings fields are defaulted so an older file still loads.
  State that belongs to a repository stays on `RepoState`; a write refreshes every tab showing that repository
  (`Workspace::refresh_soon`).
- **Status colours come from `ui::status`** (modified yellow, added green, deleted red, renamed blue, conflicted
  magenta, each with its own icon so colour is never the only sign). Reason: one place, the same everywhere.
- **Layout sizes live in `ui::layout`** (minimum window, breakpoints, panel and column limits); a view never
  hard-codes a breakpoint, and compares only unzoomed widths. Below `NARROW` the left panel folds to a rail; below
  `COMPACT` toolbar labels become tooltips and the rest goes in a More menu.
- **Zoom scales everything** (maintainer, 2026-12-15): every fixed length through `ui::zoom::px`, steps
  `zoom::STEPS` (50-300%), keys in `ui::keymap`, Ctrl+wheel, and a toolbar pill while not at 100%. Reason: a
  length outside the helper stays small at 200%.
- **Sizes follow the font**: buttons use `ui::size` tokens, rows `row_height`, badges `circle_badge`; text clips
  with `min_w_0` and an ellipsis, never a fixed width that a wider font overflows (2026-12-15).
- **One icon per idea** in `ui::icons` (a worktree is a tree, maintainer, 2026-12-15).
- **Clipped content shows a soft shade** on the edge it hides behind (`ui::edges`, theme `overlay`), only while
  something is hidden (2026-12-15).
- **Merge commits show the author's face** like every commit (maintainer, 2026-12-15).
- **Graph columns are never dropped for room** (maintainer, 2026-12-15): the table scrolls sideways; every column
  but the message is resizable, remembered per repository and fitted by a double-click on its splitter; as the graph
  column narrows it goes through the four `GraphMode` stages (maintainer, 2026-12-15).
- **Menus use the whole window height** (`ui::menus::full`) and **scrollbars always show** while content
  overflows (`overflow_y_scrollbar`, theme `scrollbar_mode = Always`), maintainer, 2026-12-15.
- **A row of buttons never overflows**: each `flex_1` button has `min_w_0` and a tooltip, or the row stacks below
  `layout::BUTTON_ROW_MIN` (2026-12-15).
- **Graph edges turn with rounded right angles** out of and into the dot, never diagonals (maintainer,
  2026-12-15); geometry is pure in `ui::graph_view`.
- **Accessibility**: focus visible, no meaning carried by colour alone, a confirmation for every destructive action.
- **A UI change is run and looked at** in both themes where it touches colour; say what was not checked.
