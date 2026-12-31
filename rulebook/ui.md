# UI

Written by agents and can be wrong: the maintainer is the authority. Patterns and traps: the
`git-eze-ui-and-layout` skill.

- **GPUI through `gpui-kit` only** (`gpui_kit::component` for widgets). Use a `gpui-kit` component before writing
  one. Reason: one UI dependency, moved on purpose (see `rulebook/dependencies.md`).
- **No blocking work on the UI thread, and no pool thread held while waiting** (maintainer, 2026-12-17: async
  everywhere): every program the app runs (`git`, `gh`, `glab`, `tea`, `az`, `josh`, `claude`) is started by
  `Runner`'s async forms, and the typed reads and writes in `src/git`, `src/forge` (the `Forge` trait returns a
  boxed `ForgeFuture`, so it stays `dyn Forge`), `src/josh`, `src/updates` and `src/ai` are `async fn`s the
  views await in `cx.spawn` / `cx.spawn_in`, so a waiting read holds no thread. Blocking HTTPS (`ureq`, for
  Bitbucket and author pictures; the tree has no async TLS client) runs on smol's blocking pool through
  `offload::unblock`. `cx.background_spawn` is only for CPU or local-disk work (rendering, parsing, the
  editor's file I/O), each listed with its reason in `ui::background_work`, whose test fails on a new one.
  Writes go through `Tab::run_write`, confirmations through `Tab::confirm`. The command line blocks once, at
  its top (`smol::block_on` in `cli::main`); library tests call the async functions with `.wait()` (test-only
  `git::Wait`); under `cfg(test)` the runner's async forms run the blocking ones, as GPUI's UI-test scheduler
  allows no wakeups from other threads. Reason: GPUI's background pool has about one thread per core, so a few
  slow provider reads (offline, a hung remote) used to stop every git read; a slow repo or network must never
  freeze the window. Watch for a dropped future: a call that became async but is not awaited does nothing, and
  clippy only warns on `let _ =` of one (two were found in the conversion, 2026-12-17).
- **All user-visible words live in `locales/en/main.ftl`** (Fluent, `decisions/i18n.md` D1), named in `src/ui/strings.rs`:
  `Text::new("id")` for words with nothing to fill in, `msg!("id", slot = value)` for a sentence. **One message is one
  whole sentence**: never join two messages, or a message and a value, into a sentence with `format!`, and never choose a
  plural in Rust (`{ $n -> [one] ... *[other] ... }` does). Reason: word order and plurals differ by language. A test
  (`app::i18n`) holds the names and slots in the source to the file. Look at a new screen once with `language = "en-XA"`
  in `settings.toml`: a word without accents was missed, and cut-off text has no room for a longer language.
- **Dark theme by default; Light, Midnight, Paper and follow-the-system available** (`ThemeChoice`), maintainer's
  direction 2026-12-14, themes added 2026-12-15. The themes are `assets/themes/git-eze.json`, written by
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
  Cancel for anything slow (`Tab::run_long`). Each phase's proof runs the action cold, without docs.
- **Every action shows that it is running, the same way** (maintainer, 2026-12-22): the header bar says what is
  happening in a few words ("Switching to topic"), with a spinner, git's percentage where it gives one, Cancel where
  it can be stopped and a line along its lower edge; what it changes is dimmed and its buttons are off until the
  result is drawn; then it says it is done ("Switched to topic"). Nothing shows for an action over in 150 ms, so
  quick ones don't flicker. No view invents its own spinner, banner or dimming: `Tab::doing` before the write.
  Reason: a branch switch gave no sign of running until it had finished. **Every route counts**: switching to a branch
  open in another worktree opens a folder, not a checkout, and said nothing until 0.1.14 (maintainer, 2026-12-30:
  "there's no actual animation"); `announce_worktree` now begins the same activity.
- **Small comforts come with the feature** (maintainer, 2026-12-30): words typed in the commit box are kept per folder
  (`app::drafts`, `drafts.toml` beside the settings) and come back; an error that names the next step has its button (a
  refused push has Pull); a time said as "6 days ago" gives the date on hover (`app::time::exact`); the switcher lists the
  branch you came from first; a folder dropped on the window opens; Fetch, Pull and Push have keys, named in their tooltips.
- **Nothing overflows its column** (maintainer's request, 2026-12-14): graph columns, left panel rows, file
  lists, detail pane, toolbar labels. Every text cell clips with an ellipsis (`ui::labels::clip`) and shows its
  full value in a tooltip. Recipe in the `git-eze-ui-and-layout` skill.
- **Ref labels** follow the familiar pattern: one label per commit (HEAD's branch, then local, remote, tags) with
  "+N", expanded in place on hover; where a ref exists is shown by icons (laptop for local, the remote's picture or
  initial, tag icon, a crossed cloud for a tag the remote lacks). Logic in `app::ref_labels`.
  A name too long for its column keeps its first letters and then "…", never only ".." (maintainer,
  2026-12-23), and its icons never disappear (maintainer, 2026-12-26): in a narrow column the chip tightens and the
  name shortens to about three letters, and the column stops at `layout::REFS_MIN`. Reason: the icons say where a
  branch is, and a name cut to ".." says nothing.
- **Consistency**: the same job uses the same component, word and behaviour everywhere; a pattern used twice
  becomes one shared function.
- **Tabs drag as in a browser** (maintainer, 2026-12-22: "like Chrome tabs"): the others make room at once along the
  bar, a mark shows the landing place on another window's bar, anywhere else opens a window under the pointer, and
  Escape puts it back. What was typed goes along; a window left empty closes. The tab menu does the same by keyboard.
- **Keyboard**: every action reachable without a mouse. **Every command lives in one table,
  `ui::keymap::commands`**, which binds its keys and fills the command palette and the shortcut sheet; a test
  refuses a key bound twice in one context. Reason: three lists drift apart (phase 13). Each command also has a
  stable kebab-case `id` (the list is `ui/keymap_ids.txt`; renaming one is deliberate) and, in `keymap::cli`, either
  its command-line equivalent (`Cli::Command("stage --all")`, checked against `cli::table`) or `Cli::UiOnly` with a
  reason; a test refuses one with neither (CLI plan phase 5). Reason: an agent is never told a command is missing
  when it is only view navigation, nor the reverse.
- **Settings and windows are shared**: a settings change goes through `app_state::update_settings` (saved
  write-then-rename, applied in every window); new settings fields are defaulted so an older file still loads.
  State that belongs to a repository stays on `RepoState`; a write refreshes every tab showing that repository
  (`Tab::refresh_soon`).
- **The app reopens what was last open** (maintainer, 2026-12-27: it forgot windows and tabs). Windows closed one
  after another (each within ten seconds of the one before) all come back; one closed earlier stays closed. Quit keeps
  every open window. A tab whose folder could not open (a drive not plugged in) stays, and is tried again. An empty window never replaces what was open before it, and a
  folder given at start is added to the session, never put in its place (`app::session::Closed`, `with_folder`).
- **Text is selected freely** (maintainer, 2026-12-28: "I don't want to just be able to select a line"): in the diff a
  drag from any character picks to any other, across lines and past the pane's edge; twice takes a word, three times
  a line. A press on the line numbers, and a plain click, still pick whole lines, and the lines a pick touches are the
  ones staged. The diff keeps its own pick (`app::text_pick`), as its rows exist only while on screen; short text
  (commit messages, blame, conflict cards) uses the kit's `SelectableText`.
- **A sideways scrollbar gets its own strip** (`layout::SCROLLBAR_STRIP`), so it never covers the last row
  (maintainer, 2026-12-28). The left panel's rows end where its scrollbar starts (`layout::SCROLLBAR_W`), or the bar
  covers the icons at their end (maintainer, 2026-12-30).
- **The main folder is not a worktree to a user** (maintainer, 2026-12-30): seen from a worktree, the branch it has
  checked out wears a home icon (`icons::MAIN_FOLDER`) left of the local one, with no label of the folder's name, and a
  double-click on it goes back there. It has the same icon in the Worktrees list.
- **A remote's branch is named in full beside a label of the same words** (`ref_labels::tell_apart`): a worktree
  folder `docker` and `fork/docker` read as one branch twice (maintainer, 2026-12-28).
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
  column narrows it goes through the four `GraphMode` stages (maintainer, 2026-12-15). By itself it grows to ten
  lanes at most (`layout::GRAPH_AUTO_MAX`); a drag or a double-click shows every lane, however many, and spare room
  before the first lane appears only once none is hidden (maintainer, 2026-12-24: "I can't make the graph bigger").
- **Menus use the whole window height** (`ui::menus::full`) and **scrollbars always show** while content
  overflows (`overflow_y_scrollbar`, theme `scrollbar_mode = Always`), maintainer, 2026-12-15.
- **A row of buttons never overflows**: each `flex_1` button has `min_w_0` and a tooltip, or the row stacks below
  `layout::BUTTON_ROW_MIN` (2026-12-15).
- **Graph edges turn with rounded right angles** out of and into the dot, never diagonals (maintainer,
  2026-12-15); geometry is pure in `ui::graph_view`.
- **A worktree's tab leads with its repository's name**, then the worktree's in grey (`Tab::tab_names`; maintainer,
  2026-12-31: "Why does the worktree name replace the tab name?"). Reason: the folder's name alone no longer said
  which repository it was.
- **The empty window lists every recent repository, then the rest of the user's repositories folder**
  (`Settings::repos_folder`, `app::repos_folder`; maintainer, 2026-12-31), as does the switcher. Linked worktrees
  are left out there: they show under their own repository.
- **A branch that syncs with one of another name carries a warning mark**, in the left panel and on Push, whose
  tooltip names it (`ref_labels::syncs_with_other_name`; maintainer, 2026-12-31). Reason: work could be pushed to
  the wrong branch. Pull on a branch with no place to sync links it to the remote's branch of the same name first
  (`Repo::pull`), and one the server lacks offers Push.
- **New commits are looked for in the background, and being offline is never an error on screen** (maintainer,
  2026-12-31): every 2 minutes for the tab in front, a fifth as often for the others (`schedule_background_fetch`).
  Such a fetch opens no sign-in window (`Mode::Background`) and says nothing when it fails; the pull request lists keep
  what was read, with one grey line (`GithubState::read_failed`). Reason: laptops lose their network all the time.
- **After a merge the app offers to tidy up, never does it by itself** (`ui::tab::tidy`, `git::tidy`; maintainer,
  2026-12-31): to whichever branch it was merged into. It stops when anything unmerged or uncommitted would go, and
  never offers a branch people keep (`is_long_lived`).
- **Two questions can come before a commit** (`ui::tab::precommit`; maintainer, 2026-12-31): files that look like a
  mistake (`git::risky`, each kind chosen by the maintainer), with ignoring them offered, and a commit to `main`,
  `master` or the default branch, not `develop` unless it is the default. Both can be overruled. Keep them rare: a
  warning that is usually wrong teaches people to click through it.
- **Publishing asks whose the repository is** (the account, or an organisation it may add to) **and for an optional
  description** (`ui::tab::publish`; maintainer, 2026-12-31).
- **A new repository starts with a README and a first commit** unless unticked, on `main` unless the user's own
  git settings name another branch (maintainer, 2026-12-31). Git's computer-wide setting is not asked: Git for
  Windows' installer writes `master` there. A folder that already holds files is still asked about first.
- **A stash's line is dashed** from its dot down to the commit it was made on (`graph::Row::top_dashed`,
  `bottom_dashed`; maintainer, 2026-12-30). Reason: it is not a branch and should not read as one.
- **The graph reads like the reference client's** (maintainer, 2026-12-17, after comparing screenshots): commits
  in date order (`git log --date-order`, so the most recently committed branch sits leftmost), every row tinted
  with its lane's colour (`LANE_TINT`, 7%), and the author's picture kept inside each dot, merge dots included.
- **The checked-out branch is not moved to the left** (maintainer, 2026-12-30: "It should follow the normal flow",
  replacing 2026-12-18's lane 0 for it): only a branch pinned with "Pin to left" keeps the leftmost lane.
- **A branch that only adds commits on top of another goes straight up from it, in the same lane and colour**
  (maintainer, 2026-12-23: "Make it go straight up, same colour"); with several above a pinned one, the newest does
  (`repo_view::lane_top`). Reason: a bend there looked like a split where nothing diverges. A stash never takes a
  branch's lane, not even above its newest commit (`graph::Layout::stash_lane`), and
  the dotted line of uncommitted changes takes a lane of its own (`RepoState::wip_lane`), so they never look as if
  they sit on those newer commits.
- **A line turns in only at the commit it comes from** (`graph::Layout::row`): two lanes waiting for the same parent
  both run down to it. Reason: joining a row early, to save width, drew a branch or stash as forked from the wrong commit.
- **Diffs are our own view** (maintainer, D2, 2026-12-15): `ui::tab::diff_view`, never gpui-kit's
  `Diff`. Tints fill the pane width, hunks are split by a divider in a theme colour, changed words get a stronger
  tint. Reason: the kit's unified tints stopped at the longest line and its divider could not be seen.
- **Invisible and unusual characters are shown** (N2k, maintainer, 2026-12-15): zero-width characters, the BOM,
  odd spaces, direction controls, control characters but tab, the soft hyphen and look-alike letters in otherwise
  ASCII lines are drawn as small boxes outlined in the theme's `warning`, with the name and code point in a
  tooltip. One classifier (`app::unusual`), one renderer (`ui::unusual::line`), used by the diff (and so the file
  view) and blame; `show_unusual_chars` under Appearance, on by default. The text is never changed, so copying and
  staging use the real characters. Reason: trojan-source and pasted invisibles hide in plain sight.
- **Editing a file in place** (N2l, maintainer, 2026-12-15): `ui::tab::editor`, gpui-kit's code editor
  in place of the diff, opened from a file row's menu, the diff and blame headers' pencil, a blame line's menu or
  Ctrl+E in the diff. Reads and writes go only through `app::file_edit` (refusals as one plain line, atomic
  save, line endings and BOM kept, UTF-8 only, 2 MB limit). Unsaved changes ask Save / Discard / Cancel before
  anything takes the editor's place, the tab switches, closes or moves, or the window closes
  (`Tab::ask_leave`, `Shell::guarded`); an Unsaved badge shows meanwhile. **A save never overwrites an outside change
  unasked** (2026-12-16): the editor keeps the `file_edit::Stamp` (length and content hash) of what it read or
  last wrote; `save_checked` refuses when the file on disk moved, and the editor asks Overwrite / Reload (which
  drops the edits only after a second confirm) / Cancel. A clean editor reloads by itself on the repository
  watcher's refresh (`Tab::reload_editor`; a gitignored file is not watched, so it is checked at save
  only). Word completion is the pure
  `app::autocomplete`, no language server. Unusual characters are framed by the kit's range decorations; a
  zero-width one has no width to frame and no tooltip there (the diff's boxes have both). Reason: a small fix
  should not need another program, and nothing typed is lost without being asked.
- **Next steps first in the palette** (N2e, 2026-12-16): with nothing typed, the command palette lists
  `app::suggest::suggestions` first ("Suggested: ..."), each a keymap command; the same list is
  `git-eze-cli suggest`. A paused operation hides everyday steps. Reason: the next step is the one the user
  most often came for.
- **The palette finds branches and commits too** (maintainer, 2026-12-22): Enter on a branch switches to it
  through `Tab::activate_ref`, as a double-click does; on a commit it selects it in the graph. Commits match by
  whole typed words among those loaded, and an id not loaded is asked of git. Reason: finding a branch by name
  should not need the left panel. The history is searched once per change of the text (`Tab::palette_typed`),
  never while drawing.
- **Drag and drop in the graph** (N2b, maintainer, 2026-12-16): a refs cell carries its first local branch.
  A drop involving the checked-out branch offers merge, rebase or cherry-pick as before. Dropping a onto b
  when neither is checked out offers "Check out b and merge a", "Check out a and rebase onto b", or Cancel
  (`app::drop::choices`). The preview compares those branches before switching; typed writes refuse dirty
  work and in-progress operations, and git refuses a branch held in another worktree. Reason: the checkout
  is explicit and confirmed, and edits are never carried to another branch silently.
- **Switching never blanks** (plan `switching-and-conflicts`, maintainer, 2026-12-18): a branch switch shows
  the new branch checked out at once and puts it back with git's reason if git refuses; a worktree switch keeps
  the graph and the old folder's files (dimmed, not clickable) until the new status is read. No step of a
  switch sets `status = None`, resets the selection of a commit still in the graph, or closes an open diff
  whose file still exists. Reason: a switch should feel like the same view changing in place, not a reload.
- **Conflicts sit in the right panel** (plan `switching-and-conflicts`, maintainer, 2026-12-18): the
  Conflicted list is above the changed files; a click opens the file's cards and editor in the centre below
  the graph; Continue / Skip / Abort replace the commit box while the operation is paused, and the banner
  only summarises. Reason: resolving is the same flow as making a commit.
- **Single lines stage from the keyboard** (N2c, 2026-12-16): Shift+Up/Down moves the diff's line selection over
  changed lines, `s` stages it (unstages in a staged diff), the diff's right-click menu has the same item, in the
  unified and split layouts; `git-eze-cli stage PATH --lines A-B` builds the same patch (`Repo::stage_lines`).
- **Commit message help** (N2g, 2026-12-16): the commit box's "Help" menu and the palette (Ctrl+Alt+T opens the
  type list) set a conventional type on the summary (`app::commit_help::with_type`, keeping a scope, `!` and an
  issue key), add the issue key the branch name carries (`feature/ABC-123-x` gives `ABC-123: `), and fill an
  empty description from git's `commit.template`; nothing typed is replaced. AI help stays the AI button.
  `git-eze-cli commit-help` answers the same.
- **Saved views** (N2f, 2026-12-16): the graph bar's Views menu (and the palette's "Switch to a saved view")
  applies a named set of filters remembered per repository (`RepoPrefs::views`); ref patterns with `*` are
  expanded against the refs that exist when applied, "the last N days" counts from that day, and a pattern that
  matches nothing shows nothing rather than everything (`app::views::SavedView::to_walk`). `git-eze-cli view`.
  A view saved in the app also keeps the graph columns (widths, hidden, order) and restores them; an older view
  without them leaves the columns alone; a view needs a name (Save is disabled, saying why) (2026-12-16).
  Clicking a view loads it whole, its search included (`SavedView.search`); each view in the menu has its own
  delete icon on the right (maintainer, 2026-12-17).
- **Graph search dims, never hides** (2026-12-16): while a search has matches the other rows show at 40%;
  "1 of N", Up/Down (and Enter / Shift+Enter) in the box step between matches, Escape clears.
- **Branch and tag names fold by slash** in the left panel (`app::name_tree`, 2026-12-16): one folder per slash
  with its count, opened and closed for the session. A rail icon opens the panel with only its section open.
- **"What happened here?"** (N2d, 2026-12-16): from a blame line's menu, the diff's menu or Alt+W in the diff,
  one panel names the line's last change, the pull request that brought it in, and every commit that changed
  the line (`git log -L`), with Show in graph and Open the pull request. The number comes from git alone (the
  merge that brought the commit in, else a squash subject's `(#N)`, `git::why`); only the title and link are
  asked of the `Forge`. `git-eze-cli why PATH LINE`.
- **Accessibility**: focus visible, no meaning carried by colour alone, a confirmation for every destructive action.
- **A UI change is run and looked at** in both themes where it touches colour; say what was not checked.

## Simple by default (maintainer, 2026-12-15)

The maintainer's direction after the token sign-in card: Git-eze must be simple to use and to configure. These
eight rules bind every new screen and every change to an old one. Reasoning and examples: the
`git-eze-ui-and-layout` skill, "Simple by default".

1. **Do it, don't explain it.** If the app can take a step safely, it takes it, and one short line says what
   happened ("Pushes from this repo now use @alice"). Reason: a button for a step that should simply happen is work
   handed back to the user (maintainer, 2026-12-15).
2. **One question at a time.** A setup is a short flow in a dialog: one decision per screen, a sensible answer
   already chosen, Back and Next. Never a long form. Reason: a page of choices makes the user read everything to
   find the one that matters (maintainer, 2026-12-15).
3. **Good defaults, hidden choices.** Show the one path most people need; everything else goes behind "More
   options", closed by default. Reason: the rare choices drown the common path (maintainer, 2026-12-15).
4. **No machinery in the main view.** No folder paths, environment variables, config keys or CLI prompts on screen
   unless the user opens "Details" (or the command log, which shows every command). Reason: the user wants the
   result, not how it is wired (maintainer, 2026-12-15).
5. **Ask at the moment of need.** Set-up happens when a feature first needs it: "Push" with no sign-in opens the
   sign-in flow, then carries on and pushes. No settings tour first. Reason: set-up out of context is skipped or
   forgotten, and the user loses the task they came for (maintainer, 2026-12-15).
6. **Settings is for changing your mind**, not first-time setup: short, grouped, searchable, each setting one line
   with its control on the right. Reason: a long Settings page that doubles as setup jumps and buries the
   setting you came to change (maintainer, 2026-12-15).
7. **Words a non-git-expert understands**: "Sign in to GitHub", not "Configure the credential helper". `GLOSSARY.md`
   gets a "UI word" column where it differs from the code word. Reason: the app is for people who use git, not
   people who know its internals (maintainer, 2026-12-15).
8. **Measured**: every flow has a click count and a word count in its phase. A change that adds steps or words to
   an existing flow needs a reason. Reason: screens grow a line at a time unless someone counts (maintainer,
   2026-12-15).

## Plain words (2026-12-18, `decisions/plain-words.md`)

- **Say what happens to the user's files and branches, not git's word for it.** Each of git's own words (HEAD,
  detached, checkout, upstream, rebase, stash, fast-forward, cherry-pick, reflog, ref, index) has one UI word in
  `GLOSSARY.md`, "Plain words", which is the list's only home. Git's word may stay beside the plain one in brackets
  ("Edit commits from here (rebase)…"), in a `_TIP` tooltip or in the command log, never alone. Reason: the app is
  for people who use git, not people who know its internals (maintainer, 2026-12-18).
- **The five toolbar words stay**: Stash, Pop, Fetch, Pull, Push, each with a plain tooltip
  (`decisions/plain-words.md` D1).
- **A confirmation** says in one or two sentences what changes, the risky part last, and names a commit by its
  message (`Tab::describe`), not its id alone.
- Enforced by `ui::scan`'s `git_words_come_with_a_plain_one` over `locales/en/main.ftl`: a
  new message with a listed word needs the plain word beside it, a `-tip` name, or a reasoned `PLAIN_ALLOW` entry;
  each listed word needs its glossary row.

## Consistent by default (maintainer, 2026-12-15)

The app must hang together: one look for one job, everywhere. The S0 audit (in the history of `plans/simple-by-default.md`, closed
2026-12-17; answers in `decisions/simple-by-default.md`) counted what was in use and listed the migration.

- **A small fixed set of buttons.** Variants: primary, secondary, ghost-icon and danger. Sizes: small and regular,
  plus the toolbar size. Each is a shared component in `src/ui`; a call site picks a variant and a size and never
  sizes a button itself (no `.xsmall()`, no `h(px(..))`, no one-off padding). Reason: the audit found gpui-kit's
  `.small()`/`.xsmall()` sizes mixed with `ui::size` tokens in the same panels, so one row holds three heights
  (maintainer, 2026-12-15).
- **One icon set, one icon size per context** (toolbar, row, inline). The same action always has the same icon and
  the same word everywhere; the map lives in `src/ui/icons.rs` and views name icons only through it. Reason: an icon
  used for two things, or two icons for one thing, makes the user re-learn the screen (maintainer, 2026-12-15).
- **A menu's items all have an icon or none do, and right-click menus have one on every item** (maintainer,
  2026-12-16, replacing "right-click menus have none" of 2026-12-15). Related actions go into submenus (Reset,
  Bisect, Compare, Copy, Tag, Patch); no flat list ending in a "More" catch-all. Reason: one icon among plain
  items reads as a highlight, and a long flat menu is hard to scan.
- **One way to show each pattern**: lists and rows, section headers, empty, loading and error states, banners,
  dialogs (header, body, footer), menus, badges and pills, and spacing and radius tokens. Each is one shared
  function; a second way to draw one is folded into the first. Reason: four banner renderers and two header
  casings already drift apart (maintainer, 2026-12-15).
- **The set, as built (S4a, 2026-12-15).** Buttons: `ui::button::{primary, secondary, ghost, danger}`, plus
  `choice` (one of a group, the chosen one primary), `split` (a button with a caret menu) and `toolbar` (the
  soft toolbar pill, plain or split), each in `Size::{Small, Regular}` from the `ui::size` rem tokens. Icons:
  the constants in `ui::icons`, drawn at `icons::{toolbar, row, inline}`. Patterns: `ui::pattern::{banner(Tone),
  heading, empty, loading, error, dialog_footer, badge}`; a sidebar section is `Tab::section_header`; all
  titles in sentence case. Bars that hold controls take `ui::size::{tab_bar, header_row, pane_header,
  dense_row}`; other fixed heights are named constants in `ui::layout`. Hover tooltips we build go through
  `ui::menus::tip`, hidden while a menu is open. **A tooltip never repeats text already on screen**
  (maintainer, 2026-12-17: "why does a button with text have a tooltip"): a button showing its label has no
  tooltip unless the tooltip says more (a shortcut, what it will do); an icon-only button keeps one;
  `labels::clip` shows its text as a tooltip only when that text was cut short. `ui::scan` fails a view that uses gpui-kit button sizes or
  variants, `Button::new`, `IconName::`/`Icon::new` outside `icons.rs`, a literal control height or its own
  banner tint, and fails when the icon map gives one picture to two constants.
- **Switch, segmented, radius and spacing (S4c, 2026-12-15).** An on/off setting is `ui::button::switch`; a group
  of two or three exclusive options (Path / Tree, Unified / Split, Changed / All files) is
  `ui::button::segmented` with `Segment`s. Corners are `ui::size::Radius::{radius_row, radius_box,
  radius_overlay}` (a circle stays `rounded_full`); spacing uses the scale steps `_0` to `_4` only, no half steps
  and no literal pixel padding (a computed indent is fine). `ui::scan` fails `Switch::new`, a kit `rounded_sm/md/lg`
  and spacing off the scale in a view.
- **Icon buttons (N2j, maintainer, 2026-12-15).** A dense pane header (the diff's) uses `ui::button::icon`:
  a small ghost button showing one `ui::icons` picture, named by a tooltip from `strings.rs`, selected while a
  toggle is on; a group of exclusive options there is `ui::button::icon_segmented` (one bordered box, the chosen
  one selected). Reason: labelled buttons pushed the diff header into a sideways scroll on an ordinary pane.
- **A folder row of a working-tree list stages or unstages the whole folder** (maintainer, 2026-12-22;
  `ui::tab::staging::folder`): in its menu, and as a button drawn always, not on hover, so Tab reaches it. Files in
  conflict there stay as they are (`Repo::stage_folder`).
- **Tags are listed newest version first** (maintainer, 2026-12-22; `app::version_order`), v0.10 before v0.9 and a
  release before its pre-releases, in the left panel and `tag list`. Create tag offers the next version in the
  repository's own style, to keep or change.
- **Wrap lines in a diff** (maintainer, 2026-12-22): a toolbar switch (Alt+Z), off by default and remembered, for the
  unified and split views. Off, the diff is drawn exactly as before. On, there is no sideways scroll, so nothing
  may be cut or covered: a word longer than the line breaks, and text stops short of the overview strip. Hunk
  steps, Find, the overview and the line selection work the same both ways.
- **The quiet looks of 0.1.6** (maintainer, 2026-12-22). A file row shows the file's name first, then its folder,
  small and muted, and the folder gives way first (`diff_pane::file_label`). The commit button says what it will do
  ("Commit 3 files") and is off, saying why, when it can't ("Stage a file first"; `staging::commit::can_commit`). A
  switch between views (`segmented`, `icon_segmented`) is quiet ghost buttons in one box, never a primary button. A
  tab's state is a shape and words, never colour alone (`shell::tab_mark`). The graph leaves only the scrollbar's
  width (`layout::SCROLLBAR_W`) free at its right edge. Reason: the name, the next step and the state are what
  people look for; everything else steps back.
- **Workspaces (N3e)**: a workspace is a named set (`app::repo_sets`), and `Tab` is one repository's view
  (`ui::tab::Tab`, maintainer, 2026-12-16; `GLOSSARY.md`). A set lives in the settings (`[workspaces]`), saved from the open
  tabs of a window; opening it fills an empty tab with the first repository and adds the others as tabs of the same
  window, leaving any already open where they are. The status overview and Fetch all read each repository in turn
  off the UI thread; one that fails is named and the rest go on. **Pull all only
  catches up** (maintainer, 2026-12-22; `app::catch_up`, the CLI's `workspace pull` too): each branch moves straight
  ahead (`git merge --ff-only --no-autostash`) or is left untouched and listed with its reason, never merged,
  rebased or stashed, whatever git's settings say. Reason: a merge in a repository not on screen is a surprise. Removing a set never touches the repositories.

## The README's pictures (maintainer, 2026-12-17)

The README shows the real app (`docs/images/`), and they are kept up to date: a change to a pictured screen (the
main window, the diff, the light theme) re-runs `ci/readme/capture.ps1` in the same change, and every release
refreshes them (`RELEASING.md`). The pictures show only the made-up repository from `ci/readme/demo-repo.sh`
(people at `example.com`): never a real repository, account, email or path. Look at each picture before
committing it.

## Markdown

- **All Markdown is drawn by `ui::markdown::view`** (the kit's `TextView::markdown` through
  `app::markdown::prepare`): pull request and issue bodies, comments and the file preview. No second
  renderer. Reason: one place for the picture policy and link routing (plan "pull request and issue
  views", phase 0, 2026-12-18).
- **Pictures are never fetched** (D1): `![alt](url)` and `<img>` become a link "alt ↗" that opens the
  browser; the image source always answers nothing. Reason: the app's only network of its own is
  author pictures.
- **References are links only outside code**: `#12`, `!12`, `AB#12` and `@login` in a provider body
  become `git-eze:` links (`app::markdown::route`) that open the pull request or issue in the app;
  code spans, fenced or indented code, existing links, web addresses and HTML tags are left as
  written. Only `http(s)` addresses ever reach the browser (`ui::markdown::is_web`).
- **Checklists are read-only** (D6): a box shows its state; ticking needs the website.

## Pull request and issue views

- **The pull request view is tabs** (D2, agent's choice 2026-12-18, to confirm): Conversation,
  Commits, Files changed, Checks, under a header that stays put; Alt+1 to Alt+4 (Ctrl+1 to Ctrl+3
  already focus the panes). The title wraps to two lines, then ends in "…" with the whole title as
  its tooltip.
- **Actions are grouped, never one flat row**: one primary action chosen by state, then Review,
  Comment and Check out, and everything else in the "More actions" menu. An action the provider
  cannot do is hidden through `Capabilities`.
- **An issue opens in the app** where `Capabilities::issue_view` allows, else in the browser.

## Nothing moves when a control comes and goes

- **A row or bar that can show a button (on hover, by permission, when data loads, while busy) is
  at least that button's height**: `layout::ROW_BUTTON_H` for a small button, a fixed height for
  a bar (`layout::GRAPH_BAR_H`). Reason: a Stage button on hover, a Cancel in the graph bar and a
  Put back in the timeline each pushed everything below them down (maintainer, 2026-12-21).

## The terminal

- **One per tab, under the graph and the diff**, remembered by height, never opened by itself (2026-12-22, agent's
  choices, to confirm). Hiding it keeps the shell; `exit` closes the panel, whatever the last
  command's code (it is the shell's too); a shell that failed (killed, or an error before anything was typed) stays
  to be read.
- **Every key goes to the program** while the terminal has the keyboard, but for: show or hide (Ctrl+Shift+`,
  Alt+F12), leave to the graph (Shift+Escape), copy, paste and scrolling (`terminal::keys::own`). Ctrl+C copies
  only when text is selected. Reason: a shortcut taken from a full-screen program is a key it can never see, and
  without a way out a keyboard user is trapped.
- **Its colours come from the theme** and stay readable on it (`terminal::colours`).
