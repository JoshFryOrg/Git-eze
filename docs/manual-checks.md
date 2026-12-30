# Manual checks

Checks a person makes at the window, beyond the gates. Agents run what they can through the screenshot harness
and record here what they saw; the rest is for the maintainer. When a check is done, note the date and move on.

## Seen running on 2026-12-17 (debug build, throwaway data)

- A merge stopped on a conflict: the "1 file needs you" banner, Resolve, the choice card (Keep current / Take
  incoming / Keep both), Save and mark resolved (`git status` agreed), Continue (the merge commit landed).
- An interactive rebase on a linear branch: the editor (Pick menus, move arrows, Suggest a plan with AI), a
  reorder, Start; two conflict stops resolved in the app with rebase wording on the cards, Continue to the end
  (`git log` agreed). A range with a merge is refused with a plain message.
- The commit menu (grouped submenus with icons: Reset, Rebase, Compare, Tag, Patch, Bisect, Copy).
- Search: matches dimmed and counted ("2 of 4"), Enter steps, the field picker and icon toggles.
- The left panel's Local, Tags, Stashes and Worktrees sections; a worktree tab; the stash node and tag labels.
- File previews (images side by side / Swipe / Onion skin, zip list, PDF page strip, a font, rendered Markdown) in both themes.
- The empty window and a repository at 900 px; the shortcut sheet; the Clone dialog.
- AI: the commit box's Write with AI against a fake `claude` (preview, progress, draft, Use this message).

## Seen running on 2026-12-28 (0.1.10 debug build, throwaway repositories, dark, 1500 x 900; results read with git)

- Reset: Hard with an edit under way (the dialog names the commits and the edit to be lost; Enter lands on Cancel) and
  Mixed; Undo brought the commits back after each. Undoing Mixed was refused when a commit had added a file: fixed.
- Text dragged in the unified, split and wrapped diff, a conflict card and blame, over a boxed character too, dark and
  light; staging a pick from one split half (`git diff --cached` held that half's lines only).
- Quit with Ctrl+Q: the app exits and its session file keeps the tab. In the terminal Ctrl+Q goes to the shell.
- Commit, push refused, pull stopping on a conflict, Keep both, Continue, push (`docs/usability-script.md`).
- Drop a commit in the middle, one already on a remote (the force-push warning), and its Undo.
- An interactive rebase: D on a row, Start, the "already on the server" question, Rewrite; undone whole from the toolbar.
- Free text selection in the unified diff and the commit message; the last line above the sideways scrollbar; the
  hover list with a worktree folder and a fork's branch of one name; a tab whose folder is missing.
- Still owed from these: revert, cherry-pick, edit message, patches, the hook banner, conflict stops, the light theme.

## Seen running on 2026-12-30 (0.1.14 changes, debug build, throwaway repository of 12,000 files with a second worktree)

- A double-click on a branch open in another worktree: spinners on the branch, its graph label and its worktree at once, then
  "Switching to forecast" over the moving line with the panels dimmed, then "Switched to forecast" (dark).
- A commit's exact date on hover, and the Fetch tooltip naming its keys (dark).
- A message typed, the window closed, the app started again: the message was in the box (light). The branch switcher.
- Still owed: a folder dropped from the file manager and the Pull button on a refused push (both covered by UI tests, not
  seen), the new keys pressed on a real keyboard, macOS and Linux, a narrow window.

## Seen running on 2026-12-30 (0.1.13 changes, debug build, throwaway repository, dark and light, 1400 x 860 and 800 x 620)

- The left panel's icons beside its scrollbar, 48 branches long.
- From a worktree: the main folder's home icon on its branch label and in the Worktrees list; a double-click on the
  label went back to it.
- Settings > Accounts: who uses the account, and how this computer signs in (Git Credential Manager and gh).
- Still owed: Accounts where gh signs in for git, with no account, and on macOS and Linux.

## Seen running on 2026-12-29 (0.1.12 debug build, throwaway repositories, dark and light, 1400 x 860)

- With `main` checked out, `develop`'s menu: Catch develop up to main; `develop` moved, `main` stayed, a backup kept.
- The menus of a branch that has parted, a tag, a remote and a tab; the left panel's filter.
- A commit's message clicked and edited in its panel: the newest and an older one (`git log` agreed); a drag picks text.
- File lists turned Z to A.
- Still owed: a real fork on GitHub, a tag deleted from a real remote, and a submodule brought along by Pull in the window.

## Seen running on 2026-12-29 (0.1.11 debug build, throwaway repository, dark and light, 1500 x 900)

- Updates: a line under each program saying what it is for; "What's new" on git (every version since the one installed)
  and Codex, read through the real `gh`.
- Settings, AI assistance, "Who answers": Claude to Codex, and the line above following it.
- `git-eze-cli ai commit-message` through the real `codex` 0.180.0 pointed at a stand-in model on the same computer: the
  message came back, and a model that tried to use a tool was stopped.
- Codex answering for real, on a made-up repository with the maintainer's own sign-in (12 short requests): every
  `git-eze-cli ai` suggestion, and Write with AI in the window (the question naming OpenAI, Send, the suggestion).

## Seen running on 2026-12-29 (0.1.10 debug build with gpui-kit 1.2.0, throwaway repository, 1500 x 900)

- The main window dark and light, a diff, the commit menu, editing a file (the kit now outlines the bracket at the caret
  and its partner) and the General page of Settings.

## Owed from 0.1.3 (built 2026-12-17 while the screen was locked; every capture came out black)

Each on a throwaway repo, debug or release build, both themes where colour is touched:
- **Rebase position**: a rebase stopped on a conflict shows "Rebasing topic: commit 2 of 3, 'Add line 3'." in
  the banner; after Continue it moves on, and it goes when the rebase ends.
- **HEAD label**: during that rebase the graph shows a HEAD label on the commit HEAD points at; right-click,
  double-click and drag on it do nothing branch-like.
- **Keep or flatten merges**: "Interactive rebase from here" over a range with a merge asks once; Keep the
  merges rebases with the merge kept (`git log --graph` agrees); Flatten opens the list without the merge.
- **Async everywhere**: the app on a large real repo, and on a repo whose GitHub remote cannot be reached
  (network pulled): history, staging and diffs stay usable while the provider read waits; author pictures and
  the GitHub panel fill in when it returns. Sign-in, an update check and Write with AI each run once.
- **README pictures**: `pwsh ci/readme/capture.ps1` for 0.1.3, each picture looked at before committing.

## Still to check, by phase (from the plan, 2026-12-14 to 2026-12-15)

The phases below were built while the session's screen was locked, so their screenshots came out black. Many
screens have been seen since in passing; these are the specific checks never recorded.

(2026-12-14: the Windows session is disconnected, `query user` shows Disc, and
`PrintWindow` gives a black frame, `p8/s8_00.png` in the session scratchpad; the app was run with scratch
`GIT_EZE_CONFIG_DIR` / `GIT_EZE_CACHE_DIR` and nothing was written to the real settings). Each needs running
on a throwaway repo and the result confirmed with `git log`:
- phase 7: every commit-menu action (reset soft / mixed / hard, revert, cherry-pick, edit message, drop, compare,
  save / apply patch, copy GitHub link); the Undo / Redo tooltips; the stash panel and the stash node in the
  graph; the failed-hook banner (Retry, Skip hooks and retry); the paused-operation banner.
- phase 8: the rebase editor at a narrow and a wide window (rows clip, buttons stay visible) in both themes;
  dragging a row; Alt+Up / Alt+Down and P R E S F D with the list focused, and typing those letters in the
  message box not changing actions; Start with a pushed commit and with a dirty tree (the confirm wording); an
  `edit` stop and a conflict in the banner, Continue / Skip / Abort; "Edit commit message…" on an older commit;
  Move up / down; Ctrl+click and Shift+click marking, Shift+Down / Shift+Up growing the marked run from the selected row and Esc clearing it, then cherry-pick and squash of the marked rows; undo of a
  whole interactive rebase from the toolbar.
- A release build (Windows GUI subsystem) as the sequence editor: only debug builds were run by git here.
- Syntax colours: a Rust, a TypeScript, a Markdown and a plain-text file in the working-copy diff, a commit's diff, file
  history, compare, a file in Browse and blame, unified and split, dark and light; a large file scrolling smoothly.
- phase 9: on a throwaway repo, a merge, a rebase, a cherry-pick and a stash pop each stopped on conflicts:
  the "N files need you" banner and Resolve; the conflicted list first with Resolve on hover and its menu; the
  editor at a narrow and a wide window in both themes (names on the panes clip, buttons wrap, conflict rows
  coloured); Next / Previous moving all three panes; each Take button and a hand edit, then Save, checked with
  `git diff` / `git ls-files -u`; Save with markers left (the question); a CRLF file and a file with a diff3
  base; the cards for deleted-by-us / -them, binary, rename/rename and a submodule; "Put back in conflict…";
  Continue after the last file; "Open in merge tool" with a GUI tool configured.
- phase 10 (2026-12-14: still Disc, first screenshot black, `p10/s10_00.png` in the session scratchpad), on a
  throwaway repo whose origin is a public GitHub repo, read-only: the PULL REQUESTS section with Mine / To
  review / All, check and review glyphs, Draft, rows clipping at the panel edge; ISSUES opening the browser;
  `#n` badges on branch labels in the graph and their click; the pull request view at a narrow and a wide
  window in both themes (header clips, action buttons wrap, description, reviewers with pictures, checks
  opening their links, commits, files, "Get the commits" then a file's diff); the toolbar Checks button and
  its menu; the banners for gh missing (point `gh_path` in the scratch settings at a missing file), not
  signed in (a scratch `GH_CONFIG_DIR`), and a remote that is not GitHub; the "Start a pull request…" dialog
  (prefill, base, draft, issues) opened and cancelled. Actions that change GitHub (create, merge, ready /
  draft, comment, approve, request changes, re-run) are checked only against the fake gh in tests, never a
  real repository.
- phase 11 (2026-12-14: still Disc, `p11/s11_00.png` black), on a throwaway repo and on `scratchpad/big`:
  Ctrl+F opens the bar with the caret in it; Enter / F3 / Shift+F3 move through matches with the graph
  scrolling to each and the tint visible in both themes; each field (message, author, id, changes, changed
  lines, file) and Aa / .*; "n of N+" and No matches; Escape and × close; typing a new search while one runs on
  the big repo (the old one cancelled, the window responsive); the bar clipping at a narrow window. Filter menu:
  author and dates prompts (a bad date's message), the chips and their ×, the flat list note; Show only / Also
  show / Hide this branch from the left panel and from a graph label, and Show everything. File history from a
  commit's file and a working-tree file (a renamed file lists its old name, a click shows the diff below, a
  double-click jumps to the graph). Blame (age bar, pictures, `^` boundary, tooltip, click jumps, Ignore
  whitespace, a CRLF file, a repo with `.git-blame-ignore-revs`, Copy link to this line). Compare: two marked
  commits, a branch with the current branch, Compare with… with a bad name; files, diffs, both commit lists,
  Swap. Checkout file from here on a clean and a changed file (the confirm). The detail pane's message with an
  address, an id and `#n` clicked; a pull request's commit clicked.
- phase 12 (2026-12-14: still Disc, `p12/s12_00.png` black), on throwaway repos: the WORKTREES section (path,
  branch, ✎ count, lock and prunable marks, tooltips, rows clipping), double-click and "Switch to this
  worktree" (the graph, WIP row and status follow; history / blame closed); the folder mark on a branch held
  elsewhere in the left panel and on its graph label; double-click on such a branch (switches straight to
  that worktree); "Create worktree from here…" from a branch (existing branch, and one already checked out asking
  for a new name) and from a commit, the folder picker then the dialog, opening after; Lock… / Unlock;
  Remove… on a clean and a dirty worktree (both confirms); Prune after deleting a folder. SUBMODULES: the
  states (○ not set up, ↕ out of date, ✎ dirty), Update / Update all with progress, double-click opening it
  as its own repo; a submodule's diff in the working tree and in a commit showing the commit summary above
  the pointer lines. LFS: the banner with git-lfs missing and not set up ("Set up LFS for this
  repository"); Track this file / all files of this type / Stop tracking from an unstaged file's menu,
  `.gitattributes` staged; the LFS badge in commit and working-tree lists; an LFS image's diff showing sizes
  and the picture, not pointer text, in both themes; Repository settings (storage, Download LFS files with
  progress, Prune with its confirm, Read locks with a server that has none or errors). A bare repository:
  the banner, Pull / Stash / Pop disabled, the right pane's reason.
- phase 13 and 13b (2026-12-14: still Disc, `p13/s13_00.png` black; the release build was launched with
  scratch `GIT_EZE_CONFIG_DIR` / `GIT_EZE_CACHE_DIR` on a throwaway repo, stayed up, wrote
  `session.toml` with the window's bounds and tab, and a second start with no folder restored it): the tab
  bar (titles clipping, ×, +, middle-click close, drag to reorder, the tab menu with Close other tabs, Move tab
  to new window and Move tab to window: X); Ctrl+T / Ctrl+W / Ctrl+Tab / Ctrl+Shift+Tab; the welcome screen's
  Pinned and Recent lists with Pin / Unpin and the open-here / new tab / new window menu; the repository
  switcher (click the repository name in the toolbar, or Ctrl+Shift+O); opening an already-open repository
  bringing its tab or window forward; Ctrl+Shift+N; a worktree's "Open in new window"; two windows on one
  repository updating together after a commit in either (and after a change in a terminal); closing one of
  two windows then quitting and restarting (only the remaining window comes back); position and size
  restored; the command palette (Ctrl+Shift+P and Ctrl+P: typing, arrow keys, Enter running the command,
  Escape) and its key hints; the shortcut sheet (F1, Ctrl+/, Escape); Alt+Left / Alt+Right after selecting
  several commits; Ctrl+1 / 2 / 3 moving between graph, files and diff, Up / Down / J / K in the file list
  opening each file, Escape closing the diff; the settings page (each switch, Save with a bad fetch number,
  git and gh paths, fonts, size − / + / Reset and Ctrl+= / Ctrl+- / Ctrl+0, the default pull request base in
  "Start a pull request…", private refs appearing in the graph) in both themes and "Follow the system"
  while the OS changes between light and dark; the diff header's Find (Ctrl+F in the diff, Enter /
  Shift+Enter, the match tint in both themes), Words / Letters / Lines, Whole file / Changes only (the hunk
  bar hidden in whole-file mode); an image's Before / After in a commit, unstaged, staged and new file; the
  Filter menu's First parent only and Merge commits only (chips, the flat-list note); the search bar's W
  (whole words) on message and author; "Browse files at this commit" and a file opened from it; a narrow
  window (tab bar, diff header buttons, settings rows clipping).
- phases 10c and 11c (2026-12-15: screenshots still black, the app was not run): the PULL REQUESTS
  filter buttons Assigned to you / Review requested from you / All (labels clipping in a narrow left panel,
  the selected one marked, the choice back after reopening the repository, the palette's three "Pull
  requests: ..." commands); "Pin to left" / "Unpin" on a local and a remote branch's menu, the pinned line in
  the leftmost lane after scrolling past the first page, another tab of the same repository following, and
  the pin back after a restart.
- phase 12b (2026-12-15: screenshots black, not looked at; the debug build was started with scratch
  `GIT_EZE_CONFIG_DIR` / `GIT_EZE_CACHE_DIR` / `GIT_EZE_DATA_DIR` on a throwaway repo with josh in the
  scratch tools folder and stayed up): the folder menu on a Tree-view folder row (three items; greyed out with
  "Install josh" when josh is missing, and its notice); "Open folder as its own repo" opening a new tab with the
  view banner (clipping on a narrow window), a commit there, then "Write back → branch" and the repository's
  graph showing it; "Update from repo" after a commit in the repository; the FOLDER VIEWS section of the
  repository settings page (program path and version, combined view prompt, split prompt, the views list and
  Open, "Clear josh data" and its confirm) in both themes.
- phase 13c (2026-12-15: the app was not run): the toolbar's Updates button and its dot when an update waits;
  the Updates page (four rows, Installed / Latest columns clipping on a narrow window, "gh is needed to update"
  with gh missing and signed out, "No release has been published yet" for Git-eze, Check now / Checking…);
  each confirm (Update and restart, Install josh, Run with the exact command) in both themes; "Install josh"
  from the folder menu opening the page and the confirm, then the folder items turning on; the settings page's
  "Check for updates daily" toggle; the palette's "Updates" command.
- phase 13d (2026-12-15: the app was not run; screenshots come out black): Repository settings, SIGN-IN FOR
  THIS REPOSITORY with one account (only "Use a different sign-in for this repository"), then with two
  (the picker, the confirm, the GitHub panel reading again as the chosen account); "Add another GitHub
  account" opening a terminal with gh's browser flow, then Check again; "Choose saved login" and "Set
  identity" prompts and the local config they write; "Back to the usual sign-in" and its confirm; both themes;
  Tab reaching every button.
- phase 13e (2026-12-15: the app was not run; screenshots come out black): with two accounts, the `@login ▾`
  button in the top bar, its list (accounts, "(this repository)", "Add another GitHub account"), a pick
  reading the GitHub panel again as that account; two tabs on different accounts showing their own; hidden
  with one account; "Switch GitHub account" in the palette; the settings toggle "Terminals follow the app's
  GitHub account" and `gh auth status` in a terminal changing on tab switch, and the "not signed in" notice;
  the Windows update confirm text, the installer's screens opening as the app quits, without the PATH question, and
  its ticked "Launch Git-eze" box opening the new version once (needs a real release with an MSI);
  both themes; Tab reaching the button.

## Owed from the closed `next-features` and `cli-and-plugin` plans

Screenshots of the Timeline panel, the bell, the review diff with its comment markers and Reply, the bisect
banner and range shading, and the workspace overview. The command line's unverified items: installing from a
pushed branch, `update install`, and `pr create` against GitHub. Review comments against real GitLab, Azure
DevOps and Gitea servers (tested on fake programs only).

## Owed from 0.1.6

On a throwaway repo, in both themes where colour is touched:
- **A large file's diff** shows before its colours, and how long that takes against 0.1.5.
- **A blocked switch**: finish it both ways, bringing the changes along and leaving them in a stash.
- **Start a CI run**: on real GitHub and GitLab repositories, from the ACTIONS section and a branch's menu; the
  notice's "Open the run"; a refusal when the token may not start runs.
- **Saved flows**: the preview, a full run, sharing, and a flow that stops.
- **Updating with a terminal busy**: the confirmation names the programs still running.
- **Installer**: a real install and an update through its new screens, with "Launch Git-eze" ticked.
- **macOS and Linux**: a window opened from a release build, and a terminal in it.

## Built-in terminal (0.1.6)

Seen running on Windows in both themes; still to try by hand: typing with an input method (Japanese, dead keys),
Ctrl+C / Ctrl+V / Ctrl+D and Alt keys on a real keyboard, Ctrl+click on a link, the clipboard both ways, moving
the tab to another window while something runs, WSL as the shell, and all of it on macOS and Linux.

## Quick test steps

1. `cargo run -- C:\repos\Git-eze`: the window opens on this repo; the graph shows the same commits, labels and
   merges as `git log --graph --oneline --all` in a terminal.
2. Edit `README.md`; within a second it appears as modified. Stage one line, commit; the graph shows the new
   commit and `git log -1` in a terminal agrees.
3. Reorder and squash the last three commits in the interactive rebase view; `git log` in a terminal shows the
   new history; abort mid-way restores the original.
4. In settings, point the `gh` path at a file that does not exist: the PR panel says GitHub is unavailable and
   how to fix it; staging and committing still work. Clear the setting: PRs appear without restarting. (Not
   `gh auth logout`: the test must not change the real login.)
5. Push a branch from the app over SSH or HTTPS: it uses the existing credential setup with no prompt from
   Git-eze itself.
6. Each action above appears in the command log with the exact command; pasting it into a terminal does the
   same thing.
