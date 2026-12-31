---
name: git-eze-ui-and-layout
description: >-
  Use in Git-eze before building or changing a view, panel, list, menu, dialog, key binding, theme colour or
  user-visible word under src/ui/ or src/app/; when the diff's line selection disappears, a list stutters or a
  window freezes; or when asked where something should sit on screen. For the git calls behind a view use
  git-eze-git-integration.
---

last-verified: 2026-12-15

# Git-eze: UI and layout

Written by agents and can be wrong: the maintainer is the authority. A living file: the change that makes it wrong
updates it in the same commit. The rules are in `rulebook/ui.md`; this skill carries the GPUI patterns the code
uses, the tab's shape and the traps. GPUI is pre-1.0: when an API here does not compile, check
https://github.com/longbridge/gpui-component and update this file.

## Windows, tabs and what they share

Each window's root view is `ui::shell::Shell` (opened by `app_state::open_window`), holding its tabs: one
`Tab` per tab. `ui::app_state::AppState` (a GPUI global) holds what every window shares: the settings
(`app_state::settings`, changed only through `update_settings`, which saves and re-applies theme, fonts and
scale), the open windows, and `app::hub::Hub` with one file watcher per repository. A write in one tab calls
`Tab::refresh_soon`, which refreshes this tab and, deferred, every other tab of that repository
(`app_state::repo_changed` calls their `refresh_soon_local`). Never update another `Tab` from inside
one: defer it (`cx.defer`), or the entity is borrowed twice. A `Tab` tells its `Shell` about itself with
`TabEvent` (`Changed`: title and session; `Duplicate`: the repository is open elsewhere and got the
focus). The session (`app::session`) is written by `app_state::save_session` on every tab or bounds change.
Tabs drag as in a browser (`ui::shell::drag`, 2026-12-22): GPUI's own drag stops at the window's edge, but the
window a press starts in keeps the mouse, so that window follows the whole drag in screen coordinates and
`app::tab_drag` (pure) says what the pointer is over. Escape is an `intercept_keystrokes`, as a key listener only
hears keys on the focused path. A `Tab` cannot change window (its inputs' listeners belong to one), so it is
rebuilt there from `tab::Moved`: **a new thing a user can type or pick in a tab goes into `Moved`, or moving the tab
loses it.** Outside the window a popup picture follows the pointer on Windows only (`ui::tab_ghost`); Wayland tells
no window its place, so there a tab can only be dragged out, or moved with the menu.

Commands: `ui::keymap::commands` is the one table (label, keys, key context, action) that binds keys and fills
the palette (gpui-kit `command::Command`, ranked by `app::palette`, `filterable(false)`) and the shortcut
sheet. Add a command there and handle its action in `Tab::render` (or `Shell::render` for tab and window
commands). The graph, file list and diff each track their own focus handle with key contexts `Graph`, `Files`,
`Diff`. File previews (binary changes, images with Side by side / Swipe / Onion skin, archive lists, PDF and video
summaries, "Open in player", and the rendered Markdown/CSV/JSON view behind the diff header's eye button) live in
`ui::tab::file_preview`: a `FileView` on `DiffExtra::File` (diff panel) or `ConflictEditor::preview` (binary
conflicts), found again through its `Target` (`file_view_mut`), whose prefix (`fp`, `fpc`) keeps element ids apart.
Everything it draws (images, a font's letters, a PDF's pages) is decoded off the UI thread into `RenderImage`s held by
the view's `Pictures` entity (`file_preview/pictures.rs`), whose release drops them: gpui's own image cache
(`img(Arc<Image>)`) keeps every decoded picture until the app quits, and dropping it there still leaves the texture.
Draw a new kind the same way, never through `img(Arc<Image>)`.
The palette, sheet, settings page, Find bar, browse and `open_repo_in` live in
`ui::tab::tools`; what the palette finds besides commands (branches, loaded commits, an id asked of git) and the
branch picker behind the toolbar's branch name live in `ui::tab::finder`, ranked by the pure `app::finder`.

**A repository's name on screen is `Settings::repo_name(root)`** (its alias, else its folder; 2026-12-24), never
`Repo::name()` or `file_name()`: those are for making folders. A place that skips it shows two names for one repository.

## Tab structure

`ui::tab::Tab` is one tab's view. It owns the open repo (`RepoState` from `src/app/repo_view.rs`),
the command log, the diff entity, the commit box and transient UI state. Rendering is split by region:
`render_toolbar`, `render_welcome` (the empty window: Open / Clone / recents; the first-launch welcome flow is `ui::tab::welcome`, an overlay that takes the tab's focus while open), `render_repo`, `render_sidebar`, `render_graph` / `render_graph_row`,
`render_diff`, `render_detail`, `render_log`. Staging lives in the child module `ui::tab::staging`
(`render_working_tree`, `render_hunk_bar`, `render_commit_box`, `run_write`, `confirm`, `refresh_soon`,
`on_diff_event`), sharing the struct. Branches, tags and remotes live in `ui::tab::branches`
(`render_sidebar`, `render_remote_buttons`, `render_banners`, `run_long`, `prompt`, the branch/remote/tag row
menus, background fetch, clone); adding and removing a remote is `branches::remotes`, which drops what was read from
the old provider (`forget_provider`) so the next refresh reads it for the remotes there are now; what menus do to
branches, tags and remotes without a checkout is `branches::elsewhere`, and the box above the panel is
`branches::filter` (`side_items` takes it into account; it goes along in `Moved`). History operations live in `ui::tab::history` (the commit menu's write
items via `commit_history_items`, merge and rebase from a branch menu, apply a patch, compare with the working
directory, the in-progress banner with Continue / Skip / Abort, Undo / Redo in the toolbar with what they do in
the tooltip, Stash / Pop and the STASHES and HOOKS sections, and the failed-hook banner with Retry and "Skip hooks
and retry"). Interactive rebase lives in `ui::tab::rebase`: `RebaseEditor` (on `Tab`, per window)
replaces the graph while open (`render_rebase`), with rows newest first, an action dropdown, drag (`on_drag` /
`on_drop` with `DraggedRow`), keys in the `"Rebase"` key context (Up/Down, Alt+Up/Down, P R E S F D,
Ctrl+Enter, Escape) and a message box for a reword or a squash group; the commit menu's rebase items come from
`commit_rebase_items`. Conflicts live in `ui::tab::conflicts`: `ConflictEditor` (on `Tab`, per window) opens from the right
panel's Conflicted list and sits in the centre below the graph, which keeps `layout::CONFLICT_GRAPH_SHARE` of the
height (`render_conflict`, laid out in `layout_view`) with one choice card per conflict ("Keep current (main)" / "Take incoming (feature)" / "Keep
both", names from `short_names`), and behind Details the current and incoming `EditorState` panes and the editable result
with conflict rows coloured by a `LineDecorationProvider`; then the save footer; other kinds get a card (`render_special`).
Resolving goes through `resolve_path`, which records the path on `RepoState::resolved` and opens the next
conflicted file. While git has paused an operation the commit box gives way to `render_op_box` (Continue, Skip,
Abort; ids `op-continue`, `op-skip`, `op-abort`), the working tree stays selected (`merge_graph` does not jump to
HEAD), and the in-progress banner keeps only its summary and Resolve. Switching: `checkout_local` and a remote
checkout onto an existing branch call `show_switch` (`RepoState::show_switch`: the label bold, the WIP row on the
new tip) before git runs and `switch_refused` (`undo_switch`) when git refuses; a worktree switch keeps the old
folder's status dimmed behind an occluding layer (`RepoState::status_stale`) until the new one is read; a refresh
keeps a selected commit still in the graph and otherwise selects and scrolls to the new HEAD, and never closes an
open working-tree diff to do so. GitHub lives in `ui::tab::github`: the PULL REQUESTS and ISSUES sections (`render_github_sections`,
filter `Tab::pr_filter`), graph badges (`pr_badge`, drawn in `render_refs_cell`), the pull request view
(`PrView` on `Tab`, per window; `github/pr.rs`: `render_pr` draws a header (title clamped to two lines, `state_pill`, branch chips, one facts strip with empty groups hidden), actions grouped by purpose (one primary by state: Ready for review on a draft, else Merge; Review menu; Comment; Check out; the rest under `pr-more`), and the four `PrTab`s, Alt+1 to Alt+4; the Conversation tab is `timeline_card`s from `PrView::timeline`), the issue view (`IssueView`, `github/issue.rs`, `render_issue`, shown after the pull request view; New issue in the ISSUES header), every body through `ui::markdown::view` with `Tab::link_router`, the toolbar
Checks button (`render_checks_button`), dialogs for merge, comments, reviews and "Start a pull request…"
(`text_dialog`, `pr_dialog`), and `gh_action` for every `gh` write; reads run from `refresh_github` and the
focused-window timer `start_github_timer`. Exploring lives in `ui::tab::explore`: the bar over the graph (`render_graph_bar`: Search, Filter, chips), the search bar (`SearchBar` on `Tab`, per window, key context `"SearchBar"`; Ctrl+F, F3, Shift+F3, Escape), graph tints from `search_hit`, `jump_to_commit` / `jump_to_rev` (pages load until the commit is there, `pending_jump` resumed after `load_more`), `Explore::{History, Blame}` replacing the graph (`render_explore`, the diff below the list), `file_explore_items` added to every file menu, `ref_explore_items` / `commit_explore_items` on ref and commit menus, and `render_message` (an `InteractiveText` with clickable addresses, ids and `#n`). Worktrees, submodules, LFS and bare repositories live in `ui::tab::worktrees`: the WORKTREES and SUBMODULES sections (`render_worktree_sections`), `switch_to_worktree` (reopens the window on another folder through `open`), `create_worktree`, `follow_held_branch` (called first by `checkout_local`: switches to the worktree holding the branch), the LFS / bare banner (`render_lfs_banner`), `lfs_file_items` (a builder added to working-tree file menus), `lfs_marks` (badge and lock in file rows), `load_diff_extra` / `render_diff_extra` (submodule summary above a diff, LFS view replacing pointer text) and `RepoPage`, the data Settings' Repository group shows (`load_repo_page`; the toolbar's Repo opens Settings there). Ctrl/Shift+click marks graph rows (`Tab::marked`, `mark`) for cherry-pick and
squash of several. The right pane follows `Selection::{WorkingTree, Commit(ix)}`; the diff replaces
the graph in the centre.

Layout follows the maintainer's familiarity direction (plan, "Familiarity"): left panel sections, centre graph with
the work-in-progress row at index 0, right panel, toolbar on top, right-click menus, diffs in the centre.

## Patterns in use

- **Long lists: `uniform_list`** with a `UniformListScrollHandle` (`Tab::graph_scroll`), `.track_scroll(...)`,
  and `.vertical_scrollbar(&handle)` from `gpui_kit::component::scroll::ScrollableElement`. The row closure
  (`cx.processor`) only builds the visible range: it also triggers `load_more` near the end and
  `request_avatars` for the visible rows, so paging and pictures follow the scroll.
- **Waiting work**: `cx.spawn_in(window, async move |this, cx| { let r = repo.status().await; this.update_in(...) })`:
  git, provider and network calls are awaited on the foreground; `cx.background_spawn` only for CPU or disk work
  (`ui::background_work` lists each, `rulebook/ui.md`).
  Writes use `Tab::run_write(window, cx, f, on_ok)`: sets `busy`, runs `f(&Repo)` off the thread, records
  `op_error`, calls `refresh_soon` (which queues behind a running refresh) and reopens a working-tree diff.
- **Showing what runs** (`ui::tab::activity`, 2026-12-22): every write is announced by
  `self.doing(s::X, about)` just before `run_write*`, `X` being a `Doing` in `strings/activity.rs` (words while
  running and when done, the toolbar button that spins, `Dims`: nothing, the changes panel, or everything). A
  scan test (`every_action_says_what_it_is_doing`) lists a write without one. The activity ends when the refresh
  has drawn the result, not when git exits. What is no write (a worktree switch: `announce_worktree`) begins the activity
  itself, `opened` marks it written, and a failed or redirected open drops it. Views only ask: `solidity` (opacity), `spins`, `is_switching`.
- **Long commands**: `Tab::run_long(label, ...)` adds git's last `--progress` line, its percentage and Cancel to
  the header bar's words (`activity_line`) and runs through `run_write`; one at a time. `run_write_with` hands a success value to its callback
  (used for the unmerged-delete second confirm). Errors go to `op_error`, shown in the banner above the panes.
- **Custom failure handling**: `run_write_full` / `run_long_full` take an `on_err`; commit and push use it to show
  the failed-hook banner (`report_hook_failure`, with a `RetryFn`) instead of the plain error. Success messages
  that need saying (a patch saved) go in `op_notice`.
- **Text prompts**: `Tab::prompt(title, fields, ok, on_ok)` opens an alert dialog with one input per field
  and gives `on_ok` the trimmed values.
- **Confirmations**: `Tab::confirm` opens `window.open_alert_dialog` with a danger OK button; every destructive
  action uses it. `confirm_as` with `ButtonVariant::Primary` is a preview before a safe action (apply a patch).
- **Step-by-step dialogs** (the sign-in dialog, `ui::tab::signin_dialog`, the model for any setup flow):
  state on the tab (`signin_flow`), the screen machine pure (`github::signin_flow::Screen`), and
  `window.open_dialog` whose builder re-runs every frame and calls back into the tab
  (`render_sign_in(dialog, ..)`), so `cx.listener` works and a `cx.notify()` redraws it. `on_ok` (Enter) runs
  Next and returns `false` to stay open; `on_cancel` (Escape) cleans up. A masked `Input` also gets Enter through
  its `PressEnter` event. Async steps use `cx.spawn_in(window, ..)` so carrying on (the push that opened it)
  has a window. Folder paths and gh's details go behind a closed "Details" button.
  "Publish this repository" (`ui::tab::publish`, Push with no remote) is the same shape with two screens;
  a step that needs sign-in closes it, opens sign-in with `After::Publish`, and sign-in reopens it.
- **git errors in words**: `branches::error_text` runs git's stderr through `git::problem::classify` and
  `plain_error`; add a pattern there (with a fixture) rather than rewording an error at a call site.
- **Submenus**: `PopupMenu::submenu(label, window, cx, builder)` (reset's soft / mixed / hard).
- **Context menus**: `.context_menu(...)` from `gpui_kit::component::menu::ContextMenuExt` with `PopupMenuItem`s, on
  commit rows, file rows and branch/remote/tag rows. An item that calls a tab method holds a
  `WeakEntity<Tab>` (`commit_action`). Toolbar dropdowns use `DropdownButton` with `.dropdown_menu`;
  `PopupMenuItem::checked` marks the remembered choice.
- **Double-click**: `on_click` with `ClickEvent::click_count() == 2` (branch rows).
- **Actions and keys**: `actions!(...)` and the `MOD!()` macro (cmd on macOS, ctrl elsewhere) in `ui::keymap`,
  bound from `keymap::commands` by `keymap::bind`; the rebase editor's letter keys stay in `rebase.rs`
  (`"Rebase"` context).
- **Middle-click autoscroll**: `ui::autoscroll::AutoScroll`, started and stopped in `render_graph`'s middle-button
  handler; Escape stops it.
- **Theme**: `cx.theme()` colours only (`muted_foreground`, `border`, `danger`, `warning`, `success`, `chart_1..5`
  for lanes in `ui::graph_view::lane_color`). `main.rs` maps `ThemeChoice` to `ThemeMode` through `Theme::change`.
- **Words**: `use super::strings as s;` and `s::NAME`; never a literal in a view.
- **Diffs**: our own view, `ui::tab::diff_view` (D2, 2026-12-15), not gpui-kit's `Diff`. The patch is
  parsed once by `git::patch::FilePatch` and laid out off the UI thread by `app::diff_rows::DiffRows::build`
  (unified rows, split pairs, word marks from `app::word_diff`). One `uniform_list` with
  `ListHorizontalSizingBehavior::Unconstrained` draws every row at `ui::size::diff_row` (the small button's
  height, so dividers can hold buttons); each row is `w_full` plus `min_w` of the longest line measured with the
  mono font's `m` advance, so tints reach the pane edge and past it under sideways scroll. Syntax colours come
  from our own `app::syntax`.
- **Wrap lines** (0.1.6, `ui::tab::diff_wrap`): a second way of drawing the same rows, never a change to the
  first. `uniform_list` can only draw one height, so wrapped rows go through GPUI's `list`, which measures the
  rows near the screen alone (20,000 lines: about 28 ms a frame in a debug build, against 30 ms unwrapped).
  What bites: `list` drops every height hint when its width changes, its first layout included, and it can only
  scroll a row to the top. So `Wrap::place` waits for the pane's width (a canvas tells the tab, with
  `cx.defer`: `on_next_frame` never runs in a UI test), and centres a row by `WrappedLines`, a guess of each
  row's lines from its characters. Everything that scrolls the diff calls `Tab::show_diff_row`, and everything
  that asks what is on top calls `Tab::diff_top`: a `uniform_list` never tells its scroll handle where its rows
  are, so `logical_scroll_top` on it always says row 0.

## Buttons, icons and patterns (one set)

The rule is `rulebook/ui.md` "Consistent by default"; `ui::scan` enforces it. How to use the set:

- **A button**: `crate::ui::button::secondary(id, Size::Small).label(s::X).on_click(..)`, wrapped in
  `ui::toolbar::pointer(.., enabled)` for the pointer cursor. Pick `primary` for the one main action,
  `danger` for a destructive one, `ghost` for an icon-only one, `choice(id, chosen, size)` for a segmented
  group, `new(id, Kind, size)` when the variant is decided at run time, `split` for a caret menu. Small in
  rows, headers, chips and banners; Regular in dialog footers, pages and the commit box. Never call a
  gpui-kit size (`.small()`, `.xsmall()`, `with_size`) or `.h(px(..))` on a control.
- **An icon**: add a constant to `ui::icons` with its one meaning in the doc comment (a second name for
  the same meaning is `pub const B: IconName = A;`), and draw it with `icons::row(icons::X)` (start of a
  row or header), `icons::inline(..)` (in text, chips, trailing marks) or `icons::toolbar(..)`. A button
  takes `.icon(icons::X)` and sizes it itself.
- **A banner**: `ui::pattern::banner(Tone::Warning, cx).child(clip(..).flex_1()).child(buttons)`.
- **Empty, loading, error**: `pattern::{empty, loading, error}(text, cx)`; a page heading
  `pattern::heading(text)`; a dialog's own footer `pattern::dialog_footer()` (Cancel first, primary last).
- **A tooltip on a plain element**: `.tooltip(crate::ui::menus::tip(text))`, never `Tooltip::new` directly:
  it hides itself while a menu is open (`menus::any_open`, from the menus built through `menus::full`).

## Text that must not overflow (recipe)

A flex child only shrinks below its content when it has `min_w_0()`, and text only ends in "…" when the cell
clips. `ui::labels::clip(id, text)` is the one helper: `min_w_0().overflow_hidden().text_ellipsis()
.whitespace_nowrap()` plus a tooltip with the full text (`clip_with_tip` for a different tooltip). Give it a
width: `.flex_1()` for the growing column, `.w(px(..))` for a fixed one, and `.flex_shrink(1.)` where a column
should give way first (author and date do; the message keeps `min_w(px(120.))`). A row of fixed columns still
needs `overflow_hidden()` on the row so the last column is cut at the pane edge rather than painting past it.

## Ref labels

`app::ref_labels::labels_for` (pure, tested) turns a commit's refs into ordered `Label`s, merging a local
branch with its upstream on the same commit. `ui::labels::label_chip` draws one with `place_icons`
(`IconName::Laptop`, `Tag`, `CloudOff` from the full catalog, so `main.rs` serves `gpui_kit::assets::AllAssets`;
the default bundle lacks them) and `remote_face` (the owner's picture from `Tab::remote_pics`, else a drawn
initial). `Tab::render_refs_cell` shows the first label and "+N"; entering sets `hovered_refs`, and a
`deferred(...)` overlay the row's own height and background (no border) extends the cell to the right with every
label; only the overlay's hover-out collapses it (the cell is occluded by the overlay, so its own hover-out would
flicker). A label on a branch tip is tinted with its lane colour (`label_chip(.., tint)`). Items: click selects, double-click
`activate_ref`, right-click `branches::ref_menu` (the same menu as the left panel).

## Layout, splitters and columns

Sizes and breakpoints are `ui::layout` only. `layout::panels(width, prefs)` decides the left and right panel
widths (and whether the left one is a rail) for the window's width each frame; `fit_columns` returns the
columns the user chose and never drops one for room (maintainer, 2026-12-15): `table_width` makes the header and
rows wider than the centre and the `graph-h` area scrolls them sideways together, with the vertical scrollbar on
the outer div so it stays at the visible edge. `graph_column(needed, two_lanes, dragged)` returns the width and
a `GraphMode` (`needed` is every lane's width, never a capped one: with the cap passed in, dragging wider only added
an empty margin and the hidden lanes stayed hidden, 2026-12-24): `Full { margin }` (extra room is a left margin
before lane 0), `Clipped` (lane 0 stays, the right lanes slide under the edge into a shade), `Compact` (under two lanes: one line of ringed dots, no edges) and
`Narrow` (under `GRAPH_NARROW`: icon header, dots at the right edge, a lane bar per row). Lanes never squash.
Column widths are saved per repo (`RepoPrefs::columns`) and as the shared default (`save_layout`); a double-click
on a column's splitter fits it (`auto_fit`, read from the mouse-down's `click_count` because the press also starts
the drag). The graph table's sideways scroll is a `ScrollHandle` (`graph_h`) so `ui::edges::shades` can shade
whichever edge hides columns.

## Zoom, sizes and fonts (2026-12-15)

- **Zoom** is `ui::zoom`: every fixed length goes through `zoom::px`, imported by name in each UI module so it
  shadows the glob-imported `gpui::px` (a test refuses a module that writes `px(` without it). Rems follow the
  theme font size, which `app_state` scales by the same zoom (gpui-kit's root sets the rem to it). **Layout maths
  is in unzoomed pixels**: `zoom::unzoom` a window width or pointer position before comparing it with anything in
  `ui::layout`, so breakpoints, column widths and graph stages all scale. Canvas painting adds `px(geometry)` to
  the real `bounds.origin`; never pass a real pixel value through `zoom::px`. `app_state.rs` and `autoscroll.rs`
  work in real pixels and keep `gpui::px`.
- **Buttons** take `ui::size::regular` or `small` (rem padding and a minimum height, no fixed height) and rows of
  them `size::gap`; gpui-kit's own sizes are fixed heights that clip a taller font. A token goes before
  `.dropdown_menu(..)` (the wrapper is not `Styled`).
- **Rows** take their height from `tab::row_height(theme)`; round badges are `labels::circle_badge` (line
  height equal to the circle, so the letter centres in any font); one icon per idea lives in `ui::icons`
  (`WORKTREE` is a pine tree).
- **A list header with a button** wraps (`flex_wrap`, `gap_x_2`) so the button drops below the title when narrow. A splitter is a `SplitDrag`
dragged with `on_drag`; the repo view's `on_drag_move` feeds `Splitter::width_at`, and `on_drop` saves the
width once (`end_split`), so a drag writes settings once, not per frame. Left sections fold through
`branches::section_header` and are saved per repo (`RepoPrefs.collapsed`).

## Graph edges (2026-12-15)

Every lane change is a rounded right angle that leaves or enters the dot horizontally (`graph_view::elbow`,
`elbow_path`, `shift_path`, pure and tested, including a "no square joins" check). A lane that only passes
through and moves over (`Row.bottom` with `a != column`) is ONE path with two turns, and its straight top half is
skipped: drawn as a straight half plus an across-first edge it meets at a square corner (seen on branchy, the
brown and green lines at "docs" and "feat(git)"). Turns are short line segments of a quarter circle:
`PathBuilder::cubic_bezier_to` drew the leftward turns square. The radius is `CORNER` (45% of a lane).

## Simple by default (2026-12-15)

The rules are `rulebook/ui.md`, "Simple by default"; the plan and its audit are `simple-by-default.md` on the
`plan/forges-and-next` branch. Why they exist: the token sign-in card (phase 15b) showed five numbered steps, eleven
checkboxes, a raw folder path and a table of gh's prompts on one scrolling Settings page. Every feature since
phase 10 pushed the same way. How to apply them when building a view:

- **Before writing a hint, ask whether the app could do the step.** Detecting gh, choosing the account folder,
  setting the git helper, checking status: do them, then show one line ("Signed in as @alice"). A problem is one
  plain line with one "Fix" button, never a paragraph of causes.
- **A setup is a dialog, not a Settings section.** One decision per screen with a default already picked, Back and
  Next. If a screen needs a scrollbar it is two screens.
- **Count before and after.** Note the clicks to finish the main task and the words on screen in the phase. If the
  change raises either, the phase says why.
- **Machinery goes behind "Details".** A path, an env var (`GH_CONFIG_DIR`), a config key, a git or gh command
  line belongs in a closed disclosure or in the command log, which already shows every command.
- **Open set-up where it is needed.** Push with no account opens sign-in, then pushes; the PR panel with no gh
  offers to install it. Settings only changes a choice already made.
- **Settings rows are one line**: label on the left, control on the right, a tooltip or "Learn more" for the
  explanation. Rare settings go in Advanced.
- **Words**: say what the user gets ("Sign in to GitHub"), not the mechanism ("credential helper"). A new UI word
  that differs from the code word gets the glossary's UI word column.

## The maintainer's corrections (keep them fixed)

- **Sample people are only Alice Smith and Bob Johnson** (2026-12-18), at example.com: the README's
  demo repository, screenshot repositories and test fixtures that show a name.
- **Text in a circle** (initials, a remote's letter) that cannot sit exactly centred goes a pixel
  high, never low (`labels::circle_badge`, 2026-12-18).
- **Push and Pull show what they would move** (2026-12-18): ↑ahead on Push, ↓behind on Pull, and nothing
  at all when there is nothing to move (2026-12-21).
- **The bar above the graph has a fixed height** (`layout::GRAPH_BAR_H`, 2026-12-21): nothing that
  comes and goes in it moves the graph. What is running is said in the header bar, not here.

- **Ref labels** (2026-12-18): the tick first, then the name, then every other icon and count at
  the end; solid fills (`labels::chip_fill`, `on_color` for a filled chip) so the text reads; the
  hover stack sits flush under the cell, chips at their own size with no gap, no box around them,
  and the chip under the pointer fills with its lane colour. Worktrees go by folder name: one
  named like its branch marks that label, any other is its own entry (`ref_labels::place_worktrees`),
  but the main folder only ever marks its branch, with a home icon (2026-12-30).
  Only the first label of the stack lines up with the graph's own; the rest follow it with no gap
  (2026-12-22). `main` and `origin/main` on one commit are ONE label, tracked or not
  (`ref_labels::remote_copy`), and Push then sets the tracking (2026-12-22).
  Dark lane colours are vivid (`assets/themes/generate.py`).
  A cut name always keeps its first letters, never only ".." (2026-12-23): the chip shrinks in its flex row
  beside "+N" and the pull request badge (no guessed reserve for them), the name has a minimum width
  (`labels::NAME_MIN_EMS`). Its icons never disappear (2026-12-26; dropping them all when they did not fit was
  reported as a fault): `ChipRoom::in_column` draws a tight chip instead, never narrower than `labels::chip_need`,
  and the column stops at `layout::REFS_MIN`, where three marks fit.

Each of these was reported by the maintainer after an agent shipped it wrong. Check a change against them
before calling it done, and add the next one here in the same change that fixes it.

- **No tooltip that repeats what is on screen** (2026-12-17): a toolbar button with its label showing had a
  tooltip saying the same word. `ToolbarButton` shows one only in a narrow window (label hidden) or when it was
  given different words; `labels::clip` measures its text at paint time and shows the full text only when it was
  cut short. Before adding `.tooltip(..)`, ask what it tells the user that they cannot already read.
- **Graph row tints are faint and greyed; the selected row is bright in its branch's colour**
  (2026-12-18): full-colour bands on every row were too bright. `tab::lane_tint` keeps a little of the
  lane's saturation at low strength; the selection and its edge bar use the lane colour itself.
- **Both halves of a split button are one height.** `button::split` takes `button::split_part`, never
  `secondary`: our sizes (`ui::size`) set `min_h` and padding while the kit sizes the caret half itself, so a
  `secondary` main half stood taller than its caret (the Checks button, twice: 2026-12-15 and 2026-12-16).
  The toolbar's own split actions use `ToolbarButton`'s caret part, which already matches.
- **A pop-up behaves like a dialog**: it dims the rest of the window, closes on a click outside and on
  Escape, and puts the keyboard in its first field when it opens, so Enter works without a click (the
  repository picker, 2026-12-16). Applies to every palette, switcher and dialog.
- **Every panel has a visible way in.** A panel reachable only by a shortcut is missing its button; the
  tooltip names the shortcut. Walk the user journey (open, switch, branch, commit, push, resolve) before
  adding a feature.
- **Right-click menus group related actions into submenus and give every item an icon** (`ui::icons`); a
  long flat list with a "More" catch-all is not acceptable (2026-12-16).
- **Don't hide a short list behind "Show all"**: a list of a handful of rows shows every row, with its
  state ("Up to date") beside it (the Updates page, 2026-12-16).
- **Two controls that look alike must differ in a way the user cares about.** Near-identical icons for a
  fine distinction (changed words vs changed letters) belong in Settings, not the pane header.
- **A context menu must stay open after a right-click**: if it closes at once, look first for a tooltip or
  hover state re-rendering under the pointer (reported 2026-12-16).
- **Contrast**: text, icons, borders and selection meet WCAG AA in every theme; a dim colour is for
  secondary text, never for the only label of an action.
- **The app must look polished, not minimal or basic** (2026-12-15): icons, themes, contrast and spacing
  are part of done. Making the toolbar softer must never strip a control's look of being a button.
- **Hovering a branch cell shows its other labels stacked BELOW the cell, with no gaps** (2026-12-15: "go
  below, not next to"). The overlay described under the graph section extends to the right; check it against
  this before changing it, and ask if the maintainer has since accepted the sideways form.
- **Every column is resizable, the graph and the message included, and its handle is visible** (2026-12-15).
- **A loading view never shows an empty or "no changes" state**: show `pattern::loading` until the read
  returns (a file read "no changes" before its diff arrived, 2026-12-15).
- **The changed-file tree starts collapsed**, folders fold and open, a collapsed folder shows its file
  count, and an "all files" view lists every file (2026-12-15).
- **The graph never draws a stub**: no line leaves a dot towards nothing (2026-12-15). One colour per branch,
  kept along its whole lane.
- **Background refreshes are quiet**: no refresh for ignored files, and nothing that hammers the PC while
  the command log looks busy (2026-12-15, `app::watch_filter`).
- **A worktree opens here, in a new tab or in a new window**; worktrees and branches can be deleted locally,
  on the remote, or both, each with a confirmation (2026-12-15, 2026-12-16).
- **Double-clicking a remote branch** (`origin/main`): no local branch creates one tracking it; a local one
  that is behind fast-forwards; one that is ahead or has diverged asks before a reset, with a backup ref
  (2026-12-16). When `main` follows another remote, `upstream/main` opens as `upstream-main`
  (`Repo::local_branch_for`), never by moving it.
- **The checked-out branch catches up from a click**: when it is behind its remote, or from the menu of any
  branch ahead of it, "fast-forward" moves it straight ahead or not at all (`repo_view::catch_up_target`,
  `Repo::fast_forward`, 2026-12-22).
- **A menu works on the branch it was opened on, not only the checked-out one** (2026-12-29: "Why can't I fast
  forward develop?", asked with `main` checked out and `develop` straight behind it). `Tab::other_branch_actions`
  lists what can be done to another branch now: catch up to its remote copy or to the current branch, switch and
  merge, push. When an item is hidden because it cannot work, check the same step the other way round.
- **A commit's message is edited where it is read** (2026-12-29: "easy to amend commits by clicking on their
  info"): a click on it in the right panel, its pencil, the menu or F2 all call `Tab::edit_commit_message`
  (`ui::tab::message_edit`), the one editor for the newest commit and older ones. The boxes sit inside the pane
  whose key context is "Files", so that context is left out while they are open, or "j" and "k" would not type.
  The click tells a link (`Tab::message_link`) and a drag that picks text from a plain click. When a message
  cannot be edited the pencil stays, disabled, and says why (`RepoState::reword_block`).
- **Every compare is a pick** (2026-12-22: "act as if I ctrl+click another row"): a compare item selects both
  rows through `Tab::pick_pair`, loading pages until both are there; never a view of its own.
- **The arrows follow the file rows on screen** (2026-12-22): `file_rows` records each row as it draws it
  (`Tab::shown_files`) and `step_file` walks that list. Never git's order: groups, folders and folding differ.
  The key context "Files" is on the lists only, never round the commit box: "j" and "k" are letters there.
- **A file opens at once** (2026-12-22): `open_diff` reads the patch and both sides together, shows the patch
  uncoloured, then adds the colours; a reload keeps its coloured rows until the new ones are ready.
- **A user can start a repository** (New repository: folder, first branch, optional first commit) as well as
  open or clone one (2026-12-16).
- **The Updates page lists Claude Code** beside git, gh and josh, since the app offers its CLI (2026-12-16).
- **The installer shows progress, a finished screen and a failure screen with its log path**; it never
  just closes (2026-12-16), for an update too, and its last screen opens the app (2026-12-22,
  `packaging/windows/git-eze.wxs`).
- **The app icon**: a tree with a real rust texture on a rust background, the tree in a lighter rust, its
  branches and trunk drawn as a git graph (2026-12-15).
- **Words**: the public line is "Git made easy" and the film nod stays private; the README assumes the user is in the repo folder and
  shows passing a repository (2026-12-15).

## Traps

- **`open_dialog` gives the keyboard to the first tab stop, which in our footers is Cancel**, so Enter cancelled
  the publish and sign-in dialogs (2026-12-31). Focus a field, or the main button's own handle
  (`Button::track_focus`), after `open_dialog` returns: a focus set before it is replaced.
- **`use super::*` in a test module under a file that has `use gpui_kit::*` imports GPUI's own `test`
  attribute**, which shadows the built-in one and recurses ("recursion limit reached while expanding
  `#[test]`"). Import what the tests use by name instead.

- **`.hover(..)` needs an `.id(..)` on the same element.** Without one GPUI keeps no hover state, so nothing
  repaints as the pointer moves on: the style stays on whichever element was under it at the last repaint (the
  stacked labels, 2026-12-30). It compiles and looks right for the first element, so move across several.
- **A splitter's mouse-down must not `stop_propagation`**: GPUI's own `on_drag` listener on the same element
  needs the press too. A resizable header column keeps its splitter in a fixed-width wrapper beside the title, or
  a long title pushes it out of reach.
- **A flex row of buttons needs `min_w_0` on each `flex_1` button** (and a tooltip for the clipped label), or
  stacking below a width (`layout::BUTTON_ROW_MIN`): without it each keeps its whole label and the row runs off
  the panel (the commit panel's "Commit and push", 2026-12-15).
- **gpui-kit's `Button` sets `cursor_default()` after the caller's styles**, so `.cursor_pointer()` on a Button
  has no effect; only link and text variants get the pointer (`issues/gpui-kit-button-cursor.md`). Our own
  clickable `div`s set `.cursor_pointer()` themselves.
- **Menus**: wrap every `context_menu` / `dropdown_menu` builder in `ui::menus::full`, which lifts gpui-kit's
  half-window cap to the window height and turns on scrolling.
- **Settings (phase S3)** lives in `ui::tab::settings`: groups and items, and the search over label, hint
  and keywords, are pure in `ui::settings_index` (add a setting there, with keywords, then draw it in
  `render_setting`). Rows use `setting_row`; controls are `switch` (gpui-kit's fixed-size switch, size picked from
  the zoom), `select` (a small button with a menu) or a small button. Text fields save on Enter or blur. Key
  context `"Settings"`: Ctrl+F search, Alt+Up/Down between groups.
- **A page that re-renders on clicks keeps its scroll in a `ScrollHandle`** it owns (`SettingsPage::scroll`:
  `.track_scroll(&h).overflow_y_scroll()` on the body, `.vertical_scrollbar(&h)` on a `relative` wrapper): with
  `.overflow_y_scrollbar()` the Settings page jumped to the top on every button press (2026-12-15).
- **Scrollbars**: use `.overflow_y_scrollbar()` (gpui-kit), never `.overflow_y_scroll()`; the theme's
  `scrollbar_mode` is `Always` (`app_state::apply_appearance`).
- **Posted mouse coordinates are client coordinates**: a `PrintWindow` shot includes the frame, so subtract
  about 8 px from x and 31 px from the shot's y (a 6 px splitter is missed otherwise).
- **A focus ring on our own element**: keep a `FocusHandle` per element with `window.use_keyed_state(id, ..)`
  (`tab_stop(true)`), `track_focus` it, and draw the ring as an absolute `inset_0` bordered child so it does not
  move the layout; GPUI turns Enter or Space on a focused element with `on_click` into a keyboard click.
- **Ctrl+wheel without scrolling the list underneath**: register `window.on_mouse_event` for `ScrollEvent` in the
  capture phase from a zero-size `canvas` and `stop_propagation` (`shell.rs`).
- **Testing the running app on Windows**: screenshots by `PrintWindow` with `PW_RENDERFULLCONTENT`; input by
  posted window messages (never the real mouse). GPUI tests a mouse-down against the hitbox hovered in the LAST
  frame, so post a move, wait a frame, then the press; a drag needs `WM_MOUSEMOVE` with `MK_LBUTTON` in wParam.
  `WM_MOUSEHWHEEL` takes screen coordinates. In PowerShell, `$h` and `$H` are the same variable.
- **A binding with no key context outranks every deeper one** (GPUI gives it the full stack depth), so a
  context-less Escape took Escape from an open menu. Give a key that should yield to menus and inputs a context
  (`Some("Tab")`); `keymap::bind` adds a `NoAction` in `"PopupMenu"` for every context-less key so F1 and
  the rest do nothing while a menu has the keyboard. Window coordinates: posted mouse messages are CLIENT
  coordinates, a PrintWindow shot includes the title bar (about 45px at 150%).
- **`overflow_y_scrollbar()` fills its maximum height**: its wrapper sizes to the box, so a `max_h` area with a
  one-line body becomes a tall empty band (the submodule summary). Scroll only when the content is long, or
  give the box a fixed height on purpose.
- **A pane header with many buttons scrolls them** (`diff-head-tools`, tracked by `diff_head_h`, shaded by
  `ui::edges`) and keeps Close outside the scroll; a plain flex row ran past a narrow pane and hid Close. Since
  N2j its controls are `button::icon` / `icon_segmented` with tooltips, so they fit an ordinary pane without
  scrolling; the scroll stays as the last resort below about 380 px.
- **Single-letter keys in a key context steal typing**: the rebase list binds P R E S F D, so the message box
  sits outside the `"Rebase"` context div; keep text inputs out of any context with letter bindings.

- **Unusual characters split a line into pieces**: `ui::unusual::line` turns a line with any into a flex row of
  `StyledText` pieces and boxes, rebasing the word / Find highlights onto each piece (a box takes a highlight's
  background). A line with none stays one `StyledText`. A new text view calls it rather than drawing its own.
- **Text and line selection are ours**: `Tab::text_pick` holds the text picked (`app::text_pick`, bytes of the line as
  shown), `Tab::line_selection` the lines it touches, as (hunk, line index). A press on the text starts a pick, on the
  numbers a line selection; whatever sets or clears one sets or clears the other. `unusual::Pieces` finds the
  character under the pointer. `selected_lines` lists the range
  in patch order; staging keeps only change lines, Ctrl+C / the menu copies them all.
- **Ctrl+Enter inside the message inputs** is consumed by the input and arrives as
  `InputEvent::PressEnter { secondary: true }`; the window binding covers the rest. Handle both.
- **Rows move after a write**: `run_write` clears `hovered_row`, found again on the next pointer move.
- **The code editor (N2l) and the window-wide keys**: a context-less Ctrl+Z / Ctrl+Y / Ctrl+F outranks the kit's
  `Input` bindings, so `editor::bind_editor_keys` rebinds them, after `keymap::bind`, in `"FileEditor > Input"`
  (same depth, later wins). Tab accepting a completion is a `capture_action::<IndentInline>` on the pane that
  dispatches the kit's `Enter` while `completion_menu_state().open`; the kit's menu itself only takes Enter,
  Escape and the arrows. Completions read other open editors' text, never the one asking (it is mid-update).
- **Asking about unsaved edits from where no window is at hand** (`open_diff` has none): `ask_leave_later` keeps
  the window handle from the last render and asks on the next frame; the shell asks before switching, closing or
  moving a tab and in `on_window_should_close` (return false, then `remove_window` once answered).
- **Never call git in a render or event handler directly**: it freezes the window on a large repo.

## What the gate cannot see

- A successful git push may offer optional GitHub sign-in once per repository
  (`RepoPrefs::push_signin_offered`, `offer_push_signin`). Persist the offer before opening the dialog so
  another tab cannot repeat it. Commit-and-push uses the same offer; a failed push never shows it.
- Graph drops between two other local branches use `Risky::MergeInto` / `RebaseBranch` to preview the
  actual branches without checking out first, then `Repo::checkout_and_merge` / `checkout_and_rebase`.
  Never preview HEAD for this case: HEAD belongs to neither branch.
- Approval and asking for changes are separate capabilities (`reviews`, `request_changes`); GitLab's
  approval remains visible while asking for changes is hidden.

How it looks. Run the app on a throwaway repo and screenshot both themes where colour is touched; say what was not
checked (real keyboard chords, light theme by eye).

## Deliberately not done

- **The diff draws no `@@` header**: each hunk's divider row says "Lines 10–24 · fn name" (`hunk_label`) in a
  band of the theme's `border` colour and holds that hunk's Stage / Unstage / Discard; the bar above the diff
  holds only the selected-lines buttons, or the note that staging is off while whitespace is hidden.
- No language but English yet, and no picker until there are two (`decisions/i18n.md` D3); `language` in
  `settings.toml` sets one by hand. No mirrored layout for right-to-left languages (D2, open).
