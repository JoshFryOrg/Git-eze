# Simple by default: easy to use and to configure

status: planned (2026-12-15), nothing built. Decisions D1-D3 are below.
branch: `plan/forges-and-next` holds this plan. Building it means one branch per phase, `phase/18<letter>-simple-<name>`.
priority: this plan comes before the CLI, AI, forge and next-feature plans. Every one of them adds screens, so the
rules here apply to them from the start.

## Why (the maintainer's direction)

> "this is a horrible UX design. We should going forward and now look at how we can make Git-eze simple to use and
> configure." (maintainer, 2026-12-15, on the token sign-in card)

What went wrong with the token card, and why it matters beyond that card:
- It shows everything at once: five numbered steps, eleven checkboxes, a permissions block, a raw folder path, two
  other sign-in ways and a table of gh's prompts, all on one long scrolling page.
- It explains the machinery (GH_CONFIG_DIR folders, credential helpers, gh's questions) instead of just doing it.
- It hands the user work the app could do: "Use this account for git here" is a button, when it should simply
  happen.
- It is buried inside Settings, so you scroll past other settings to reach it, and the page jumps.

Every feature added since phase 10 (accounts, josh, updates, the commit-graph speed-up, AI and CLI settings) has
pushed in the same direction. This plan sets the rule and then pays down what is already there.

## The rules (they go into `rulebook/ui.md`, and the `git-eze-ui-and-layout` skill gets the reasoning)

1. **Do it, don't explain it.** If the app can take a step safely, it takes it, and a short line says what happened
   ("Pushes from this repo now use @alice").
2. **One question at a time.** A setup is a short flow in a dialog: one decision per screen, a sensible answer
   already chosen, Back and Next. Never a long form.
3. **Good defaults, hidden choices.** Show the one path most people need. Everything else goes behind "More
   options" (progressive disclosure), closed by default.
4. **No machinery in the main view.** No folder paths, environment variables, config keys or CLI prompts on
   screen, unless the user opens "Details" (or the command log, which shows every command).
5. **Ask at the moment of need.** Set-up happens when a feature first needs it. "Push" with no sign-in opens the
   sign-in flow, then carries on and pushes. There's no settings tour first.
6. **Settings is for changing your mind**, not for first-time setup. It is short, grouped and searchable, and each
   setting is one line with its control on the right.
7. **Words a non-git-expert understands**: "Sign in to GitHub", not "Configure the credential helper". The glossary
   gets a "UI word" column where it differs from the code word.
8. **Measured**: every flow has a click count and a word count in its phase. A change that adds steps or words to an
   existing flow needs a reason.

## Phases

- **S0: rules and audit.** Write the rules above into `rulebook/ui.md` and the skill. Then audit every screen and
  setting: the toolbar, sidebar, graph, commit panel, staging, conflicts, Accounts, Settings, Updates, josh folder
  views, worktrees, the palette and first launch. For each one record its clicks, words, and the machinery it shows,
  with before screenshots. The output is a ranked list of fixes in this plan, and no code.
- **S1: sign-in, redone** (the card that prompted this plan). Sketch:

  ```
  +-- Sign in to GitHub ---------------------------+
  |                                                |
  |   ( ) Sign in with the browser                 |
  |   (o) Paste a token                            |
  |                                                |
  |                          [ Cancel ]  [ Next ]  |
  +------------------------------------------------+

  Paste a token:
  +-- Sign in to GitHub ---------------------------+
  |  Create a token on GitHub, then paste it here. |
  |  [ Copy link ]  [ Open GitHub ]                |
  |                                                |
  |  This repo needs:  Contents, Pull requests     |
  |  (read and write)          [ Change... ]       |
  |                                                |
  |  Token  [•••••••••••••••••••••]                |
  |                          [ Back ]  [ Sign in ] |
  +------------------------------------------------+

  Done:
  |  Signed in as @alice. Pushes from this repo    |
  |  now use @alice.                     [ Done ]  |
  ```

  - The app works out gh's presence (offering to install it if it is missing), the account folder, the git helper
    and the status check, all without being asked. Problems show as one plain line with a single "Fix" button.
  - The permission checklist sits behind "Change…". The default is worked out from what the repo uses.
  - The account switcher in the top bar gets "Add account…", which opens this flow.
  - Pushing, or opening the PR panel, with no account opens it too.
  - **Built (2026-12-15, `phase/18b-simple-signin`).** The "Sign in to GitHub" dialog
    (`ui::workspace::signin_dialog`, pure `github::signin_flow`) replaces the card. Ways in: "Add account…" in
    the switcher, Settings > Accounts (now a short list plus Add account), the palette, the GitHub panel's
    button, and a push or "Start a pull request" with no account (the push asks only when git has no credential
    helper either, so a credential-manager user is not stopped). The browser way runs `gh auth login --web`
    with no terminal and shows the one-time code.
  - **Measured: main path, sign in with a token for this repo** (words are what is on screen for the flow,
    counted from `ui/strings.rs`; clicks exclude typing the token on GitHub):

    | | Before (card in Settings) | After (dialog) |
    | --- | --- | --- |
    | Clicks | 4 and a scroll: open Settings, scroll to the card, Open in browser, click the field, Sign in | 5, of which 3 can be Enter: open (Add account, or the push itself), Next, Open GitHub, Sign in, Done |
    | Words | about 480 (374 in the card, about 110 in the Accounts block above it) | 66 over three screens (14, 35, 17) |
    | Machinery shown | folder path, gh's four prompts, credential helper, `GH_CONFIG_DIR` notes | none; folder and token store behind a closed Details |

    One more click than before, for the Done screen and the one-question-per-screen rule; in exchange the push
    that opened the dialog carries on by itself (saving pressing Push again) and words drop by about 85%.
- **S2: first launch.** A three-screen welcome:
  1. Open or clone a repo.
  2. Sign in to GitHub, which can be skipped.
  3. Pick a theme.

  Tools found on the machine (git, gh, josh) are checked quietly, and only a missing one is mentioned, with an
  Install button.

  **Built** (branch `phase/18c-simple-welcome`, on 18a with 18b merged in; D3: three screens, each skippable).
  A card over the empty tab, "1 of 3" with dots, Skip (Esc), Back, Next (Enter), Finish on the last screen.
  Shown only when the app starts with no repository, no session and `welcome_done` unset; Finish or Skip sets
  it; the palette's "Show welcome again" opens it later. Screen 1: Open folder…, Clone…, up to five recents by
  name (opening one moves on to screen 2 by itself). Screen 2: Sign in (the real 18b dialog) or Skip for now;
  with gh missing, one line and an "Install it" button (winget or brew; on Linux the apt command to run). Screen
  3: five live theme previews (System shows dark and light halves), click or arrow keys apply at once. git is
  checked quietly: only a missing git shows a line, on every screen, with Install Git. The empty window (no
  repo) is now the icon, the name, Open folder… / Clone… and up to eight recents, nothing else.

  | Measure | Before | After |
  | --- | --- | --- |
  | Clicks to open a first repo | 2 (Open repository…, folder picker) | 2 (Open folder…, folder picker); Clone is now beside it |
  | Clicks through the whole welcome, skipping all | n/a | 1 (Skip) or Esc |
  | Words on the first-launch screen | ~35, plus git's version line | ~25 on screen 1 (title, one line, two buttons, Recent) |
  | Machinery shown | git version, "uses your own git and gh" | none unless git is missing |

  Owed: screenshots of the three screens and the empty window at desktop and narrow widths, and at 150% zoom.
  The capture on 2026-12-15 came back black (session locked); the gates are green.
- **S3: Settings, simplified.**
  - Groups: General, Appearance, Accounts, Repository, Advanced. Add a search box.
  - Each setting is one line. Explanations become a short tooltip or "Learn more".
  - Advanced holds commit-graph, watcher, josh and update channels.
  - Fix the page jumping on click.
  - **Built (2026-12-15, `phase/18d-simple-settings`, on 18c).** A search box over a side list (General,
    Appearance, Accounts, Repository, Advanced); search filters label, hint and keywords across every group
    (pure `ui::settings_index`, tested). Each setting is one row: label, muted hint, and a switch, select or
    small button on the right; no On/Off bars, no Save button (text fields save on Enter or leaving them), fetch
    is a select. Advanced: update check, commit-graph speed-up, hidden refs, terminals follow, josh, and program
    paths behind Details. Accounts keeps S1's list. The repository page is now the Repository group (the
    toolbar's Repo opens it): identity and GitHub account one line each, LFS one line when used; saved login,
    locks, folder views, the undo/clear actions (confirmed) and paths under More options and Details. Updates:
    no config key, small buttons, up-to-date programs behind Show all, signed-out gh offers Sign in. Keys:
    Ctrl+F search, Alt+Up/Down (Ctrl+PgUp/PgDn) between groups. Stored keys unchanged; scroll fix kept.
    There is no watcher or update-channel setting to move, so none was invented.

    | Measure | Before | After |
    | --- | --- | --- |
    | Change theme | 2 (open, theme button) | 3 (open, select, pick), or 2 plus typing "dark"; a select replaces five buttons |
    | Set this repo's identity | 2 (Repo, Set identity) | 2 (Repo, Change…) |
    | Update gh | 2 + confirm | 2 + confirm (up-to-date rows folded) |
    | Words, Settings first screen | ~330 (one page) | ~45 (General: four rows and hints, side list, search) |
    | Words, repository settings | ~120 | ~25 with More options closed |
    | Words, Updates | ~60 | ~25 when everything is current |
    | Machinery shown | "git on PATH", fetch "0 = never", config key, full paths, josh program path | none; paths behind Details |

    One more click to change theme, for the one-line select rule. Owed: screenshots of each group, search, and
    Updates at desktop and narrow widths and 150% zoom; the capture on 2026-12-15 came back black (session
    locked). Gates green.
- **S4: the rest of the audit's list**, a phase per few items, highest-ranked first: likely the toolbar overflow,
  the staging panel's header buttons, the conflict resolver's first screen, the josh folder views and the
  Updates page.
- **S4a: consistency (fixes 6, 10; audit 11; the banner and header patterns)** (`phase/18e-simple-consistent`,
  from `phase/18d-simple-settings`). Built `ui::button` (primary, secondary, ghost, danger, plus choice, split
  and the toolbar pill; Small and Regular from the rem tokens), `ui::icons` as the one action-to-icon map with
  `toolbar` / `row` / `inline` sizes, `ui::pattern` (banner, heading, empty, loading, error, dialog footer,
  badge) and `menus::tip` (hover tooltips hidden while a menu is open). Open repository keeps the open folder;
  the file tree shows one folder picture with its chevron; recent repositories a git folder; the stash row
  menu's Apply and Pop show the toolbar's Pop icon. Sidebar titles are sentence case. `ui::scan` holds it, with
  negative controls.

    | Measure (views, outside the component files) | Before | After |
    | --- | --- | --- |
    | Button size systems | 2 (kit `.small()` 41 / `.xsmall()` 40, plus `ui::size` 103) | 1 (`button::Size`, 2 sizes) |
    | Button variants written at call sites | `.primary()` 37, `.ghost()` 16, `.danger()` 5 and `.when(.., primary)` 14, kit default | 0: 8 constructors (primary 16, secondary 80, ghost 16, danger 3, choice 14, split 2, new 2, toolbar) |
    | `Button::new` / `DropdownButton::new` at call sites | 129 / 2 | 0 / 0 |
    | Direct `IconName::` / `Icon::new` | 77 / 28 | 0 / 0 (48 constants, each picture once) |
    | Icon sizes | 3 untokened (`size_4`, kit small, kit xsmall) | 3 tokens (toolbar, row, inline) |
    | Literal control heights | 11 | 0 (4 size tokens, 2 layout constants) |
    | Banner looks | 12 hand-tinted strips in 4 renderers + 2 more | 1 (`pattern::banner`, 3 tones) |
    | Section header casings | 2 ("Local (3)", "PULL REQUESTS (0)") | 1 (sentence case) |
    | Tooltips over an open menu | row tooltips drew over the menu | hidden while a menu is open (ours; kit button tooltips unchanged) |

    Not folded yet: the sidebar's small "no pull requests" notes keep their own look (a closure that cannot
    borrow the window), the four banner functions keep their names (they decide what to show, the strip is
    shared), and `switch` / `segmented` and the spacing / radius tokens are left for S4e. Gates green. Owed:
    screenshots of the toolbar, sidebar, banners, conflict view and Settings at desktop and narrow widths; the
    capture on 2026-12-15 came back black (session locked).
- **S4b: push and publish, conflicts, commit panel, staging, commit menu (fixes 2, 7, 8, 9; audit 13)**
  (`phase/18f-simple-fixes`, from `phase/18e-simple-consistent`).
  - **Push with no remote (fix 2).** Push in a repository with no remote opens "Publish this repository": screen
    one picks "Create it on GitHub" (chosen) or "Use an existing remote address"; screen two asks the name (from the
    folder, Private ticked) or the address. gh creates it (`gh repo create <name> --private`, never `--source` or
    `--push`), the user's git adds `origin`, and the push sets the upstream (`-u <remote> HEAD`, no question; it
    already did for a branch with no upstream). No gh account: "Create it on GitHub" goes through the sign-in dialog
    and comes back to the name screen. git failures the app recognises (behind, stale lease, sign-in, SSH key, not
    found, offline, remote exists, nothing to push, local changes, lock) read as one sentence through
    `git::problem::classify` (pure, tested) and `branches::plain_error`; git's text stays in the command log.
  - **Conflict resolver (fix 7).** One card per conflict: both versions (first eight lines) and "Keep current
    (main)", "Take incoming (feature)", "Keep both", with the real branch names. Ours / Theirs read Current /
    Incoming everywhere. The side panes, the editable result with git's markers, previous / next and "Keep both,
    incoming first" sit behind Details. Every button Small.
  - **Commit panel (fix 8).** Amend and skip-checks behind "Options", closed by default (open while either is
    ticked): "Change the last commit instead", "Skip checks before commit", the flag only in the tooltip.
  - **Staging diff (fix 9).** One row per hunk, "Lines 10–24 · fn name", with its own Stage / Unstage / Discard;
    the line buttons show only once lines are selected. The diff component cannot hide its own `@@` header.
  - **Commit menu (audit 13).** Ten everyday items; tags, worktree, rebase and move, compare variants, browse,
    patches and the other copies under "More".

    | Measure | Before | After |
    | --- | --- | --- |
    | Push with no remote | 1 click, then a dead end ("this repository has no remote") | 3 (Push, Next, Publish), or Push then Enter twice; then it pushes |
    | Words, publish screens | 4 (git's error) | ~25 (screen 1), ~15 (screen 2) |
    | Resolve one conflicted file | 3 (Resolve, Take ours, Save) | 3 (Resolve, Keep current (main), Save) |
    | Words, conflict view | ~60 plus the file with raw markers | ~20 per card plus the two previews; no markers unless Details |
    | Commit | 2 (type, Commit) | 2 |
    | Amend | 2 (tick, Amend commit) | 3 (Options, tick, Amend commit) |
    | Words, commit panel | ~30 | ~20 |
    | Stage a hunk | 2 | 2 |
    | Words, hunk bar (one hunk, nothing selected) | ~25 (header twice, three buttons, hint) | ~10 (Lines 1–4, Stage, Discard, hint) |
    | Commit menu items | 24 (26 with marked commits) | 10 (+2 with marked) and More (15) |
    | Machinery shown | git's error, `<<<<<<<` markers, "--no-verify", `@@ -0,0 +1,1 @@` | none unless Details or a tooltip |

    One more click to amend or reach a rare commit-menu item, for the closed-by-default rule. Fixed on the way: the
    zoom scan failed on `ui::scan` itself on 18e (its `px(` are patterns); it is skipped with the reason. Not done
    here (done in S4c): the toolbar, clone dialog, sidebar, strings with commands, josh, worktrees, the
    shortcut sheet, and S4a's leftovers (switch / segmented, spacing and radius tokens, the sidebar's small notes).
    Owed: screenshots of both publish screens, the conflict cards and Details, the commit panel with Options
    open and closed, the hunk rows, and the commit menu, at desktop and narrow widths; the capture on 2026-12-15
    came back black (session locked). Gates green (`cargo fmt --check`, clippy `-D warnings`, `cargo test`: 296
    passed).
- **S4c: the rest of the audit (15 to 21), S4a's leftovers and the `@@` header** (`phase/18g-simple-rest`, from
  `phase/18f-simple-fixes`).
  - **Toolbar (15).** Clone and Open are one Open button: a click picks a folder, its caret (or a right-click)
    offers "Open repository…" and "Clone…". The Repo button is gone (Settings' Repository group), and so is
    Refresh (F5, Ctrl+R, the palette). The narrow More menu drops the same two. The Log button's "stays
    highlighted" was checked in code: it shows `selected` only while the log is open.
  - **Clone dialog (16).** Its own dialog: "Address", "Save in" with Choose…, and a quiet "Clones into
    C:\Users\me\tool" line updated as you type (the name is added inside a folder that already holds files,
    `branch_ops::clone_target`, tested). The shared footer: Cancel, then Clone (primary, regular), off until there
    is an address; Enter clones.
  - **Sidebar (17).** A repository not on GitHub has no pull request or issue section at all. Signed out reads
    "Sign in to GitHub to see pull requests." with Sign in; the `gh auth login` text and its Copy button are gone.
    The warning box is `pattern::banner`; the small notes are `pattern::note`.
  - **Strings with commands (18).** The slow-history banner has a Speed up button (it writes the commit-graph; the
    command only in its tooltip and the log) instead of Copy command. Force push, force delete, apply patch,
    skip checks, merge tool, submodule, PR, folder-view clearing, updates and account texts are plain words; the
    commands stay in the command log. The skip-checks tooltip keeps `--no-verify` (S4b's choice).
  - **josh folder views (19).** A folder's menu shows no folder-view items until josh is installed (was three
    greyed items and "Install josh"); "Folder history" (the same as "Open folder as its own repo") is gone. The
    view banner names the repository and folders, the path in its tooltip. "josh data" reads "folder views".
  - **Worktrees (20).** Rows already showed the folder name; the created dialog, both remove confirmations and
    the "open in another worktree" question now name the folder too. Copy path stays in the menu.
  - **Shortcut sheet (21).** A "Find a shortcut" box takes the keys when the sheet opens and narrows by name or
    key, in the table's order ("No shortcut matches"). Esc is caught before the box, so it closes the sheet from
    the box or the sheet (code path checked; a real key press is owed with the screenshots). Not done: grouping
    the rows under area headings (the keymap table has no area field yet).
  - **S4a's leftovers.** `ui::button::switch` (Settings' switches) and `ui::button::segmented` (Path / Tree,
    Unified / Split, Changed / All files). Radius tokens `ui::size::Radius::{radius_row, radius_box,
    radius_overlay}`, 37 sites moved; spacing keeps to the steps `_0` to `_4`, 9 sites moved. `ui::scan` now
    fails `Switch::new`, kit `rounded_sm/md/lg` and off-scale spacing (with negative controls). The sidebar notes
    are `pattern::note`.
  - **The `@@` header (S4b's follow-up).** gpui-kit's `Diff::hunk_separator` has `Simple` (a thin divider);
    every diff uses it, so `@@ -0,0 +1,1 @@` no longer shows. No change to the kit was needed.

    | Measure | Before | After |
    | --- | --- | --- |
    | Toolbar buttons, wide, repo open | 13 labelled + 3 menus (Clone, Open, Repo, Refresh among them) | 10 labelled + 3 menus (one Open with a caret) |
    | Open a folder | 1 (Open) | 1 (Open) |
    | Start a clone | 1 (Clone) | 2 (Open's caret, Clone…), or the welcome's Clone… |
    | Clone | 3 (URL, folder, Clone) | 3 (address, folder, Clone), or 2 keeping the home folder plus Enter |
    | Words, clone dialog | ~20 ("Folder (the repository's name is added when it is not empty)") | ~10 + the "Clones into" line |
    | Sidebar, repo not on GitHub | header + 3-line note (~20 words) | nothing |
    | Sidebar, gh signed out | ~30 words, 3 buttons, a command | 8 words, 1 button |
    | Folder menu without josh | 3 greyed items + Install josh | none |
    | Find a shortcut | scroll a list of ~60 | type 2 to 3 letters |
    | Machinery shown | `git commit-graph write`, `gh auth login`, `git am`/`apply`, `--force-with-lease`, `refs/josh/`, full worktree paths, `@@` | none outside tooltips, Details and the command log |

    One more click to start a clone from the toolbar, for one Open button instead of two (the welcome screen
    still has Clone… beside Open folder). Gates green (`cargo fmt --check`, clippy `-D warnings`, `cargo test`:
    298 passed). Screenshots: the capture worked this time (2026-12-15, the session was not locked; the first-run
    welcome came back clear), but the app was not driven to the toolbar, clone dialog, sidebar, sheet, folder
    menu and diff, so those screenshots are owed, at desktop and narrow widths, with Esc on the sheet pressed for
    real.
- **S5: a usability pass.** Ask someone new to the app to do five tasks: clone, commit, push, open a PR, resolve a
  conflict. Note every hesitation. Fix those and repeat.

  **Usability script (for the maintainer to run).** About 20 minutes. Use a person who uses git but has not seen
  Git-eze. Use a fresh profile (`GIT_EZE_CONFIG_DIR`, `GIT_EZE_CACHE_DIR` and `GIT_EZE_DATA_DIR` set to empty
  folders) and a throwaway GitHub repository they may push to. Prepare a second clone that already pushed a change
  to the same line of `README.md`, so task 5 has a conflict. Read each task aloud as written. Don't point, and
  don't name buttons. Ask them to think aloud. If they are stuck for two minutes, help them, and count it as a
  stop.

  1. **Clone**: "Make a copy of this repository on your computer: <address>."
  2. **Commit**: "Change one line of README.md in any editor, then save that change in the history with a
     message."
  3. **Push**: "Send your change to GitHub."
  4. **Open a PR**: "Make a new branch, commit something on it, and ask for it to be reviewed on GitHub."
  5. **Resolve a conflict**: "Bring in the latest from GitHub. When the two versions disagree, keep both lines,
     and finish."

  **What to watch for:** where the eyes go first; any pause over three seconds; a wrong click (and what was
  expected there); words they read aloud twice or ask about; a trip to Settings or the terminal; a dialog closed
  without finishing; a message they don't understand; anything that changes on screen without them noticing.

  **Where to record:** one row per hesitation in the table below: the task, what they did or said, the screen
  (and screenshot), and a guess at the cause (which rule, R1 to R8 or C1 to C3). Then rank them like the S0 audit,
  and the fixes become S5a.

  | Task | What happened (their words) | Screen / shot | Cause (rule) | Fix |
  | --- | --- | --- | --- | --- |
  | | | | | |

## Maintainer decisions

### D1. Should this plan come before the CLI, AI, forge and next-feature plans?

status: answered

**Evidence:** The token card (`phase/15b-token-login`, screenshot `scratchpad/tokenlogin/s3.png`) shows how fast
screens grow without rules. The CLI and AI plans each add a Settings section and several dialogs.

- **A. Yes: S0 to S3 first, then the other plans follow the rules (recommended).** Example: AI settings arrive as
  one switch plus "More options", not a new long page. Drawback: CLI and AI start a few phases later.
- **B. Only S0 (the rules) first; S1 to S5 run alongside the others.** Example: new screens follow the rules, but
  the old ones stay as they are for longer. Drawback: the app is uneven for a while.

**Recommendation:** A, because the sign-in and Settings fixes touch the same code the CLI and AI plans would extend.

**Answer:** A, simplicity first (maintainer, 2026-12-15).

### D2. Which sign-in should the flow put first?

status: answered

**Evidence:** Your locked-down machines use a pasted fine-grained token (your sheet, 2026-12-15). Most personal
machines sign in fastest through the browser (`gh auth login --web`).

- **A. Browser first, "Paste a token" one click away (recommended).** Example: most people click Next and approve in
  the browser. Drawback: on locked-down machines it takes one extra click.
- **B. Paste a token first.** Example: matches your work sheet exactly. Drawback: slower for everyone else, who first
  have to make a token.
- **C. Remember the last way used on this machine.** Example: after the first time, it opens on whatever you used.
  Drawback: the first time is still a guess.

**Recommendation:** C with A as the first-time default, because each machine soon opens on the way it uses.

**Answer:** Paste a token is the default, and the browser login is still offered (maintainer, 2026-12-15). S1's first screen therefore opens on "Paste a token".

### D3. Should the welcome flow show on first launch?

status: answered

**Evidence:** Today the first launch opens an empty window, and every setup step is reached through Settings
(`src/ui/app_state.rs::open_initial`).

- **A. Yes, three short screens that can be skipped (recommended).** Example: open a repo, sign in or skip, pick a
  theme, and you're in. Drawback: one more thing to keep up to date.
- **B. No: an empty window with three big buttons (Open, Clone, Sign in).** Example: the same choices, on one
  screen. Drawback: no theme choice, and no gentle check that the tools are installed.

**Recommendation:** A, because it is the moment people decide whether the app is simple.

**Answer:** A, three screens that can be skipped (maintainer, 2026-12-15).

## Audit (S0)

Done 2026-12-15 on `phase/18a-simple-rules` (branched from `phase/15-look`), release build, throwaway config,
cache and data folders, against a throwaway repo with three branches, a merge, a tag, a stash and a merge conflict.
Driven by posted window messages only; screenshots by PrintWindow, 1400x900, dark theme. Screenshot folder (the
scratchpad, not kept): `C:\Users\Admin\AppData\Local\Temp\claude\67d516b75587fd6b\39f2d85e-4f14-41af-8e4f-e8b3d6a0c6d7\scratchpad\simple\shots`. Screens not reachable on this machine (josh folder views, worktrees list, the
account switcher with two accounts, the PR panel on a GitHub repo, the command palette, which needs a real Ctrl
chord) were audited from `src/ui` and `src/ui/strings.rs`. The token sign-in card is on `phase/15b-token-login` and
is already being redone in S1, so it is not re-audited here: it would rank first.

Clicks are from the screen's starting point to its main task done; words are what is on screen at 1400x900.
Rules are the eight "Simple by default" rules (R1 to R8) and the three "Consistent by default" rules (C1 buttons,
C2 icons, C3 patterns) in `rulebook/ui.md`.

### Ranked fixes, highest impact first

| # | Screen | Clicks | Words | Machinery shown | Breaks | Proposed fix | Shot |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | Settings, Accounts block | sign in to a 2nd account: 1 + terminal + 2 | ~110 in the block, ~330 on the page | "Credential helper: manager", "GITHUB (gh)", "your gh", three "Do it yourself" links, "Use GitHub sign-in for git" | R1, R3, R4, R6, R7, C1 | Take Accounts out of Settings into the S1 flow; Settings keeps one line "Signed in as @x  [Change]". | `02-settings.png` |
| 2 | Push with no remote / no sign-in | Push: 1, then a dead end | 4 | lowercase git error "this repository has no remote" | R5, R7, C3 | Push with no remote opens "Publish this repo" (add a remote or create it on GitHub), then pushes; with no account opens sign-in, then pushes. **Done (S4b).** | `16-push-no-remote.png` |
| 3 | Repository settings | set identity: 2 | ~120 | the repo's full path twice (clipped), "SIGN-IN FOR THIS REPOSITORY", "origin is not an https remote", "FOLDER VIEWS (JOSH)", "josh program Not found", "Clear josh data" always visible | R3, R4, R7, C3 | Split into Identity (one line), Sign-in (one line + Change), and everything else behind "More options"; hide paths behind Details; show josh only once installed. | `09-repo-settings.png` |
| 4 | Settings, the rest | change theme: 2 | ~200 | "git on PATH", "gh on PATH", "Fetch every (minutes, 0 = never)", "Show other tools' private refs", a 4-line label about switching gh's active account | R3, R4, R6, C1 | S3 groups (General, Appearance, Accounts, Repository, Advanced) and search; programs, private refs, terminal follow and graph speed-up into Advanced; toggles as switches on the right, not full-width On/Off bars. | `02-settings.png`, `03-settings-3.png` |
| 5 | Updates page | update gh: 2 + confirm | ~60 | "turn off with no_update_check = true in settings", "Versions are looked up through your gh", "no release has been publis..." | R4, R7, C1 | Drop the config key (it is a Settings switch already); one line per program with a small button on the right; hide rows that are up to date behind "Show all". | `06-updates.png` |
| 6 | Button sizes and variants (C1) | | | | C1 | Make `ui::button::{primary, secondary, ghost_icon, danger}` x `{small, regular, toolbar}` and migrate every call site (list below). | `08-conflicts.png`, `17-staging-diff.png`, `06-updates.png` |
| 7 | Conflict resolver | resolve one file: 3 (Resolve, Take ours, Save and mark resolved) | ~60 + file | raw `<<<<<<< HEAD` / `=======` / `>>>>>>>` markers in the result pane; "Ours"/"Theirs" | R4, R7, C1 | Show the result as clean text with the two choices as cards ("Keep main's version / Keep feature's version / Keep both"); markers only under Details; one button size per row. **Done (S4b).** | `08-conflicts.png` |
| 8 | Commit panel | commit: 2 (type, Commit) | ~30 | "Skip hooks (--no-verify)" always visible; "Amend previous commit" always visible | R3, R4, R7 | Put Amend and Skip checks behind a small "Options" disclosure; label "Skip checks before commit"; keep the flag in the tooltip. **Done (S4b).** | `07-repo-conflict.png` |
| 9 | Staging diff | stage a hunk: 2 | ~25 | the hunk header `@@ -0,0 +1,1 @@` shown twice; "Stage hunk" in a bar far from the hunk | R4, C3 | One hunk header row with its own Stage button; drop the duplicate bar; hide `@@` numbers (line numbers already show them). **Done (S4b).** | `17-staging-diff.png` |
| 10 | Icons (C2) | | | | C2 | Move every icon into `ui::icons` (today one entry, `WORKTREE`); give menu items icons all or none (the commit menu has one icon in 30 items). | `13-commit-menu.png` |
| 11 | Tooltips over open menus | | | a row tooltip ("Merge topic", "On main: WIP stash") draws over the context menu's items | C3 | Hide hover tooltips while a menu or dialog is open. | `12-commit-menu.png`, `13-commit-menu.png` |
| 12 | Section headers and banners (C3) | | | | C3 | One `section_header` with one casing (sentence case); one `banner(kind)`: today the error banner, the merge banner and the sidebar's PR info box are three looks. | `09-repo-settings.png`, `16-push-no-remote.png` |
| 13 | Commit context menu | any action: 2 | ~110 (30 items) | "Checkout this commit (detached)", "Interactive rebase from here...", "Cherry-pick commit", "Save as patch file..." | R3, R7 | Keep the ten common items; move patch, rebase, move up/down, compare variants under "More". **Done (S4b).** | `13-commit-menu.png` |
| 14 | First launch, no repo | open: 2 (button, folder picker) | ~35 | "git version 2.56.0.windows.2", "uses your own git and gh" | R4, R7, S2 | S2's welcome flow; the git version only when git is missing or too old. Clone sits only in the toolbar; give it a second big button. | `01-first-launch.png` |
| 15 | Toolbar | | 13 labelled buttons + 3 dropdowns | "Repo" next to "Settings" (two settings) | R3, R7, C3 | Fold Repo into Settings' Repository group; Clone and Open into one "Open..." menu; keep Undo/Redo, Stash/Pop, Fetch, Pull, Push, Branch. Show the Log button's state only while the log is open (it stayed highlighted after closing). **Done (S4c).** | `07-repo-conflict.png`, `14-command-log.png` |
| 16 | Clone dialog | clone: 3 (URL, folder, Clone) | ~20 | "Folder (the repository's name is added when it is not empty)" | R7, C1, C3 | Label "Save in" with the final folder shown as you type; dialog footer per the shared dialog (primary right, regular size; today small). **Done (S4c).** | `18-clone-dialog.png` |
| 17 | Sidebar | | ~40 | "PULL REQUESTS (0)" upper case beside "Local (3)"; a 3-line note "origin is not on GitHub" | C3, R1 | Same header casing; hide the PR section when the repo is not on GitHub instead of explaining. **Done (S4c).** | `07-repo-conflict.png` |
| 18 | Strings with commands in them (code) | | | `SLOW_GRAPH` ("Running `git commit-graph write --reachable`"), `GH_SIGNED_OUT` ("Run `gh auth login` in a terminal"), `UPD_GH_SIGNED_OUT`, `JOSH_CLEAR_BODY` ("refs/josh/ ... git update-ref"), `ACCT_ADD_BODY` ("separate gh config folder"), `ACCTS_GIT_GH_OK` ("Change git config"), `MERGE_TOOL_TIP`, `FORCE_PUSH_DESC` | R1, R4, R7 | Each becomes an action ("Speed up" button, "Sign in" flow) with the command only in Details or the command log. **Done (S4c).** | (code) |
| 19 | Josh folder views (code, `ui/workspace/folders.rs`) | open a view: 3+ | | filter text, "josh program", the view banner | R3, R4, R7 | Hide the whole feature until josh is installed; call it "Folder as its own repo"; filter text behind Details. **Done (S4c).** | (code) |
| 20 | Worktrees (code, `ui/workspace/worktrees.rs`) | add: 3 | | full paths in every row, "Copy path" | R4 | Show the folder name with the path in the tooltip. **Done (S4c).** | (code) |
| 21 | Shortcut sheet | | ~120 | | C3 | Fine as is; group by area with headers, and close on Esc (posted Esc did not close it; check with a real key in S4). Esc **done (S4c)**; grouped under area headings **done** (2026-12-16, `next/0.1.2`, `keymap::Area`). | `11-shortcut-sheet.png` |

### Consistency inventory (C1 to C3)

**Buttons today** (counted with `rg` over `src/ui`, 2026-12-15): two size systems mixed in the same panels.
- gpui-kit sizes (on buttons and on icons): `.small()` 62 call sites (13 files), `.xsmall()` 42 (12 files: `staging` 7, `labels`, `branches`,
  `github`, `worktrees` 5 each, `conflicts`, `shell`, `signin`, `workspace` 3 each).
- Our tokens: `ui::size::small` 59, `ui::size::regular` 36.
- Fixed heights at call sites: `h(px(26.))` x3, `h(px(36.))` x2, and one each of 8, 20, 24, 32.
- Variants: `.primary()` 32, `.ghost()` 11, `.danger()` 5, `.outline()` 2, the rest default.
- Seen on screen: four heights in one conflict view (xsmall chips, small Close, regular footer), full-width On/Off
  bars in Settings beside checkboxes in the commit panel, full-width Update/Install bars on the Updates page,
  three segmented-control looks (Theme, Path/Tree, Unified/Split), and danger buttons always visible (Back to the
  usual sign-in, Clear josh data).
- **Target**: `ui::button` with `primary`, `secondary`, `ghost_icon`, `danger` and sizes `small`, `regular`,
  `toolbar` (the existing `Workspace::tool`); one `switch` for on/off settings; one `segmented`.
- **Migration list**: every `.xsmall()` site to `small`; every kit `.small()` to the token; the fixed heights in
  `workspace.rs` and `toolbar.rs` to tokens; Settings toggles to `switch`; Updates bars to small buttons.

**Icons today**: 47 distinct `IconName`s at about 75 call sites, all named directly except `icons::WORKTREE`.
- One icon, two things: `Package` is the submodule header and nothing else today, but `FolderOpen` is both "Open
  repository" and an expanded folder in the file tree (`workspace.rs:2646`).
- Two icons, one thing: stash is `Archive` in the toolbar, rail, sidebar and ref label, but stash pop is
  `ArchiveRestore` only in the toolbar and plain text in the stash menu; Settings is `Settings` for app settings and
  `FolderCog` for repository settings, under two names ("Settings", "Repo").
- Sizes: toolbar uses `size_4`, rows use the kit default, labels their own: three sizes with no tokens.
- **Target**: an `icons.rs` map from action to icon (`STASH`, `STASH_POP`, `OPEN_REPO`, `SETTINGS`, ...), sizes
  `icons::{TOOLBAR, ROW, INLINE}`; menus all with icons or none.

**Patterns today**:
- Banners: four renderers (`branches.rs::render_banners`, `history.rs::render_history_banners`,
  `folders.rs::render_view_banner`, `worktrees.rs::render_lfs_banner`) plus the sidebar info box.
- Section headers: `branches.rs::section_header` for the sidebar, ad hoc elsewhere; casing differs ("Local (3)" vs
  "PULL REQUESTS (0)", "Git LFS" vs "SIGN-IN FOR THIS REPOSITORY", "Programs" vs "GITHUB (gh)").
- Dialogs: three footers (Clone: Cancel then primary, small; Settings: Save then Close, regular, at the top;
  conflict: primary first, at the bottom).
- Error text: three helpers (`branches.rs::error_text`, `github.rs::gh_error`, `updates.rs::error_message`).
- Radius: `rounded_sm` 17, `rounded_md` 11, `rounded_full` 5, `rounded_lg` 2, `rounded_none` 2: no token.
- Spacing: `gap_2` 64, `gap_1` 43, `px_3` 34, `py_1` 28, `px_2` 24, `p_3` 17 and nine rarer values.
- **Target**: `ui::pattern::{section_header, row, empty, loading, error, banner, dialog_footer, badge, pill}` and
  `ui::size` spacing and radius tokens (`gap`, `pad`, `radius`).

**Scan test idea** (an S4 task): a unit test in `src/ui/mod.rs` that reads every `src/ui/**/*.rs` file (like the
keymap's double-binding test) and fails on `.xsmall()`, a kit `.small()` on a `Button`, `.h(px(` on a button,
`IconName::` outside `icons.rs`, `rounded_*` outside `size.rs`, or a new `fn render_*banner`. An allowlist file
holds the sites not yet migrated, and the test also fails when the allowlist names a site that is already clean, so
the list only shrinks.

### Suggested S4 order

S1 (sign-in, covers 1) and S3 (Settings, covers 4) as planned; then S4a buttons and the scan test (6, 10, 12);
S4b push and publish at the moment of need (2); S4c repository settings and updates (3, 5); S4d conflicts and the
commit panel (7, 8, 9); S4e menus, toolbar, sidebar and strings (11, 13 to 20).

### D4. Should a push to GitHub open the sign-in dialog when git already has a login?

status: answered

**Evidence:** In S1 (`phase/18b-simple-signin`), a push opens the dialog only when there is no gh account AND git has
no credential helper. Many people push through a credential manager and never set up gh.

- **A. Only when git has no login either (recommended, as built).** Example: someone using a credential manager pushes
  as before, and sees sign-in only when starting a pull request. Drawback: their repo isn't tied to a chosen gh account.
- **B. Always, when there is no gh account for the repo.** Example: every push from a repo without an account
  offers sign-in first. Drawback: it gets in the way of people whose pushes already work.

**Recommendation:** A, because it never blocks a push that works today.

**Answer:** Ask the user (maintainer, 2026-12-16): when git can already push but the repo has no gh account, the push goes ahead and the app asks once whether to sign in to GitHub for this repo (Yes / Not now); it never blocks the push.

## Seen running (2026-12-15)

Release build of `phase/18h-simple-verify` on Windows 11 at 150% DPI, throwaway config, cache and data dirs, a fake
`gh` (signed in as `octo-dev`, nothing real touched). Captured by PrintWindow, driven by posted window messages.
Screenshots: `C:\Users\Admin\AppData\Local\Temp\claude\67d516b75587fd6b\39f2d85e-4f14-41af-8e4f-e8b3d6a0c6d7\scratchpad\verify\shots` (temporary; re-take before relying on them).

| Screen | Shots | Result |
| --- | --- | --- |
| Welcome 1-3, light 3, empty window (wide, narrow) | 01-04n | ok after fix (signed-in state on step 2) |
| Sign-in: start, token, details, Done, failed + Details | 10-14 | ok after fix (plain refusal text, Details left) |
| Settings, each group, search (wide, narrow) | 20-25n | ok; nav labels centred (left) |
| Open menu, narrow More menu, clone (typed, Esc) | 30-31c | ok after fix (More drew an empty box) |
| Updates | 40 | ok after fix (repeated "not signed in" note) |
| Main window, commit Options | 50, 60 | ok after fix (Options centred, buttons overflowed) |
| Conflict cards and Details (wide, narrow) | 70-71n | ok after fix (big gap above the files) |
| Commit menu and More | 80-81 | ok |
| Shortcut sheet: F1, search, Esc | 90-92 | ok |
| No-remote repo, hunk rows, split diff | 100-111 | ok after fix (empty band under the hunk bar) |
| Publish, publish to GitHub | 120-121 | ok |
| Commit detail, ref hover, command log | 130-140 | ok |

Fixed in `b742832`. Not seen: gh-missing sign-in, 150%/75%/200% zoom, the other themes, branch menus, stash,
rebase, cherry-pick/revert, search, blame, compare, worktrees, submodules, LFS, PR panel, account switcher, the
palette (Ctrl chords are not postable), moving tabs between windows. josh was not installed.

### Second pass (2026-12-15)

Screenshots: `C:\Users\Admin\AppData\Local\Temp\claude\67d516b75587fd6b\39f2d85e-4f14-41af-8e4f-e8b3d6a0c6d7\scratchpad\verify\shots2` (temporary).
Commits on `phase/18h-simple-verify`: `f2bcbcf` (all seven defects above, the narrow file-list squeeze, Updates
table), `9cec24a` (D1), `7fadaf1` (toolbar at 200%).

- Fixed: Settings nav left-aligned; clone fields as tall as Choose; narrow More on the pill, menu Open then Clone;
  Updates and the PR panel read through an app-added account when the user's own gh is signed out (no "Sign in"
  while signed in); josh row only once installed (or under Show all); graph header icon below 64px; Escape closes
  a menu and window-wide keys (F1) do nothing while one is open (a context-less binding outranked the menu);
  "The token allows:" with no repo; the commit box scrolls and the file lists keep about four rows; at 200% the
  toolbar scrolls sideways instead of pushing Settings off the window.
- Seen, ok: zoom 75/150/200 (main window), Light, Midnight, Paper, clone dialog, Settings, Updates, commit
  context menu, branch menu in Light, search bar in Light, welcome steps 1-3.
- Not fixed, gpui-kit: unified tints stop at the longest line, and the simple hunk divider is nearly invisible
  (`issues/gpui-kit-diff-unified-width-and-divider.md`; D2 below).
- Small, left: the branch menu shows an icon only on "Create worktree from here"; typing in the search bar showed
  no highlight in the shot (may need Enter; not confirmed); at 200% the scrolled toolbar has no edge shade.
- Not seen yet after the second pass: covered in the third pass below.

### Third pass (2026-12-15)

Screenshots: `C:\Users\Admin\AppData\Local\Temp\claude\67d516b75587fd6b\39f2d85e-4f14-41af-8e4f-e8b3d6a0c6d7\scratchpad\verify\shots3` (temporary).
A scratch repo with a topic branch, an LFS file (git-lfs 3.8.0), a local submodule and a linked worktree; the
fake `gh` answers `pr list/view/checks`, `repo view`, `run list`, `issue list` from `src/github/fixtures` and
lists two accounts. Commits on `phase/18h-simple-verify`: `603a3e7`, `b20def0`, `9b54c98`.

| Flow | Shots | Result |
| --- | --- | --- |
| Search: typing highlights live | 01 | fixed: searches 300ms after typing pauses (was Enter only); match rows no longer shift the graph 2px; "1 of 5" no longer clipped |
| Stash: menu, with message, toolbar, apply, pop (refused, then ok), delete with confirmation | 10-19 | ok |
| Worktrees: menu, open in new tab, new window, remove | 20-29 | fixed: menu icons on some items only; removing a worktree open in another window left that tab on "could not start git (os error 267)", now its tabs close |
| Submodules: section, menu, update, commit diff | 30-34 | fixed: an added submodule said "Submodule moved", "(was at" lost its bracket, a tall empty band under the summary |
| LFS: badge, LFS view, file menu | 35-37 | ok |
| File history, blame | 40-42 | ok (narrow pane clips the date and blame code; not changed) |
| Compare with current branch | 44 | ok |
| Cherry-pick, clean and conflicting (Resolve, take incoming, Continue) | 45-50 | ok; the bar lags the app's own write by about 2s |
| Revert, conflicting (Abort) and clean | 51-55 | fixed: Abort ran at once and threw away resolved conflicts; it now asks (87) |
| Interactive rebase from here, Drop, Start, on a throwaway branch | 57-62 | ok |
| Diff header on a narrow pane | 34, 36 | fixed: buttons ran past the edge and hid Close; they scroll with an edge shade, Close stays |
| Command palette (Ctrl+P), fuzzy "stsh" | 70-71, 74-75 | ok; Escape clears the query, a second Escape closes |
| Moving a tab to another window | 72-73 | ok |
| Light: account switcher, PR panel and PR view, comment dialog, Abort confirmation, conflict cards | 80-89 | fixed: PR filter's chosen button was pale grey, now the shared `choice` (primary) |
| gh missing: sign-in dialog, Details | 91-92 | ok (Escape did not close it after opening from the palette; Cancel does) |
| Toolbar at 200% | 95 | fixed: an edge shade while buttons are hidden (faint in Dark: the theme's `overlay`) |

Also fixed: branch, stash and worktree right-click menus carry no icons (rule in `rulebook/ui.md`); tooltips wrap
at 480px (the hooks path ran off the window); the commit panel's two buttons stack below 360px ("Stage all and
commit" was clipped at the default width).

Small, left: the removed worktree stays in Recent; the right-clicked graph row is not marked while its menu is
open; a section header shows a tooltip even when its text fits; "Command palette" is listed inside the palette.
**Done** (2026-12-16, `next/0.1.2`): a removed worktree leaves Recent (`Settings::forget_repo`); the right-clicked row is
marked while its menu is open (`Tab::menu_row`); a section header keeps its tooltip only when its title may be cut
(estimated, `labels::surely_fits`: the real width is not known while building the element); the palette leaves
itself out (`tools::in_palette`).
Not run: creating a worktree through the app (it needs the OS folder picker), josh (not installed).

### D3. When git stops for conflicts, should the window show one bar or two?

status: applied

**Evidence:** shots `47` and `52`: a red bar ("Stopped for conflicts. Press Resolve ... or press Abort ...") sits
above the yellow bar ("A cherry-pick is in progress. 1 file needs you." with Resolve, Continue, Skip, Abort);
both say what to do next (`history.rs` `explain`, and the in-progress bar).

- **A. One bar: the yellow one (recommended).** Example: only "A cherry-pick is in progress. 1 file needs you."
  with its buttons. Drawback: the plain "press Resolve, then Continue" hint goes; the buttons carry it.
- **B. Keep both.** Example: as now. Drawback: two bars and about 90px say the same thing.
- **C. One bar with the longer text.** Example: the yellow bar reads "Stopped for conflicts: press Resolve, then
  Continue." with its buttons. Drawback: a longer line wraps on narrow windows.

```text
A:  [ A cherry-pick is in progress. 1 file needs you.   Resolve  Continue  Skip  Abort ]
B:  [ Stopped for conflicts. Press Resolve ... or press Abort ...           Dismiss ]
    [ A cherry-pick is in progress. 1 file needs you.   Resolve  Continue  Skip  Abort ]
```

**Recommendation:** A, because the buttons already say the next step and one bar keeps the graph higher.

**Answer:** A, only the yellow bar (maintainer, 2026-12-16).

**Applied** (2026-12-16, `next/0.1.2`): the red bar no longer shows a stop for conflicts
(`history::shows_as_error`); a real error stays red. Test: `a_stop_for_conflicts_is_not_shown_as_a_red_error`.

### D2. How should the diff show where one hunk ends and the next begins?

status: applied

**Evidence:** shot `a13`: the kit's 4px divider is `muted` at 35% opacity, a shade off the background; the kit has no
option for its colour (`issues/gpui-kit-diff-unified-width-and-divider.md`).

- **A. A stronger muted colour in the themes (recommended).** Example: a line the colour of the panel borders
  between hunks. Drawback: inline code in PR text and empty-state circles get a little darker too.
- **B. Show "N lines hidden" rows.** Example: `12 lines hidden` in small grey text between hunks. Drawback: a
  24px row per hunk, more text.
- **C. Wait for gpui-kit.** Example: nothing changes now. Drawback: hunks run together until upstream acts.

```text
A:  9  row 9          B:  9  row 9
    ─────────────         ··· 12 lines hidden ···
    22 row 22             22 row 22
```

**Recommendation:** A, because it keeps the thin divider the maintainer chose and only makes it visible.

**Answer:** Build our own diff component if gpui-kit can't do it (maintainer, 2026-12-15). Tints reach the right edge, and the divider between hunks is drawn by us in a theme colour that is easy to see. This lands together with N2i (whitespace and word-level diffs), which needs the same control over rendering.

**Applied** (2026-12-15, `phase/20a-diff-view`, commits `9c7dfdc`, `92daa6b`): our own diff view,
`ui::workspace::diff_view`, replaces gpui-kit's everywhere. Tints fill the pane; each hunk has a divider in the
theme's border colour saying "Lines 10–24 · fn name" with its Stage / Unstage / Discard. No syntax colours (the
kit's highlighter is crate-private). The issues/ file is deleted.

### D1. Should the welcome card keep one height on every step?

status: applied

**Answer:** A, fixed height with the footer pinned; and only one Skip on step 2 (maintainer, 2026-12-15).
Landed in `9cec24a` (`WELCOME_CARD_H`, shots `d-welcome1`-`3`).
