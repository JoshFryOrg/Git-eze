---
area: cli
---

# The command line and the Claude Code plugin

The maintainer's answers from the cli-and-plugin plan, kept when the plan was deleted on 2026-12-16 with every phase built (in the history). Rules: `rulebook/cli.md`.

## Decisions


### D6. How should the command line reach the running app on each operating system?

status: applied

**Evidence:** The plan left the choice to phase 4 (Crates). `windows-sys` 0.61.2, `libc` 0.2.191 and `getrandom`
0.3.4 are already in `Cargo.lock` through gpui (none yanked, all MIT OR Apache-2.0, crates.io API 2026-12-16);
`interprocess` is not, and its licence field changed between releases.

- **A. Our own small endpoint over crates already in the tree (recommended).** Example: `src/control/endpoint.rs`,
  about 350 lines, with a test that reads the pipe's DACL back. Drawback: the Unix half is ours to keep correct and
  was only type-checked here (CI's Linux job compiles it).
- **B. The `interprocess` crate.** Example: one listener type for both. Drawback: a new dependency tree to vet and
  follow, and the DACL and peer-uid checks still need our own code.

**Recommendation:** A, because it adds no new code from outside and the security checks are ours either way.

**Answer:** A, our own small endpoint (maintainer, 2026-12-16).

### D7. What should a second start of the app with no folder do when one is already running?

status: applied

**Evidence:** Single instance (D3) says `git-eze <path>` sends `repo.open`; it does not say what a bare start (Start
menu, desktop shortcut) does. Built in `src/main.rs` `hand_over`.

- **A. The running app opens a new window (recommended).** Example: clicking the shortcut again gives a second
  window of the same app, sharing settings. Drawback: someone who only wanted to bring it forward gets a window.
- **B. The running app comes to the front, no new window.** Example: the shortcut acts like switching to it.
  Drawback: no way to get a second window from the shortcut.

**Recommendation:** A, because it matches "New window" in the app's own menu and loses nothing.

**Answer:** A, a new window (maintainer, 2026-12-16).

### D5. Should the Windows installer put `git-eze-cli` on the PATH?

status: applied

**Evidence:** The `.msi` now installs `git-eze-cli.exe` beside `git-eze.exe` (`packaging/windows/git-eze.wxs`),
but adds nothing to PATH. It is built on Linux by `wixl`, whose support for the `Environment` element has not been
checked. The plugin's skill can look in the install folder (`%LOCALAPPDATA%\Programs\Git-eze` style) instead.

- **A. No PATH change; the skill and `git-eze --help` name the folder (recommended).** Example: an agent runs
  `"<install folder>\git-eze-cli.exe" theme get --json`. Drawback: a person must type the full path or add it
  themselves.
- **B. The installer adds the folder to the user's PATH.** Example: `git-eze-cli status` works in any new
  terminal. Drawback: needs `wixl` support checked (or a different packager) and a clean uninstall test.

**Recommendation:** A, because it ships now and B can follow without changing any command.

**Answer:** "Check if we can have it as an option, and enable by default." (maintainer, 2026-12-16): the installer offers "Add git-eze-cli to PATH", ticked by default; needs wixl's Environment support checked (or another packager) and an uninstall test.


### D1. Should the command line be the same `git-eze` program or a separate one?

status: applied

**Evidence:** Release builds on Windows are marked as windowed programs (`src/main.rs:3`,
`windows_subsystem = "windows"`), so text they print does not appear in the terminal that ran them and the terminal
does not wait for them to finish; an agent would see no output and no exit code. The binary already runs headless
for one job (`git-eze --sequence-editor`, `git::rebase::helper_main`), so a subcommand dispatch at the top of
`main` is easy everywhere else.

- **A. One package, two programs: `git-eze` (the app) and `git-eze-cli` (the command line), sharing all code
  (recommended).** Example: in PowerShell `git-eze-cli theme set light --json` prints a result and sets
  `$LASTEXITCODE`; `git-eze theme set light` also works (it hands over to `git-eze-cli`); double-clicking
  `git-eze` opens the window as today. Drawback: two files to install and put on `PATH`; the installers and release
  archives change.
- **B. One program, `git-eze <subcommand>`, that attaches to the parent console on Windows.** Example:
  `git-eze status` prints in the terminal. Drawback: on Windows the prompt returns before the program finishes,
  output interleaves with the next prompt, and exit codes are lost to the shell, so agents cannot rely on it there.
- **C. One program built as a console program on Windows.** Example: `git-eze status` works everywhere. Drawback:
  starting the app from the Start menu or a shortcut flashes a black console window behind it (or needs a launcher
  trick), which the app does not do today.

**Recommendation:** A, because it is the only shape where Windows terminals get output and exit codes without the
app gaining a console window.

**Answer:** A, "Two programs, shared code": `git-eze` (the app) and `git-eze-cli` (maintainer, 2026-12-15).

### D2. Where should the Claude Code plugin live?

status: applied

**Evidence:** A marketplace is any git repo with `.claude-plugin/marketplace.json`; a private one is reached with the
user's own git credentials (`gh auth login` then `gh auth setup-git`), with no token in the plugin
(https://code.claude.com/docs/en/plugins/host-marketplace.md, read 2026-12-15). The skill's command list must match
the installed CLI (this plan, "Staying in step").

- **A. In this repo, under `plugin/`, with a small marketplace file at the root (recommended).** Example: `claude
  plugin marketplace add Rix-Group/Git-eze` then `claude plugin install git-eze@git-eze`; a PR that adds a
  command also regenerates the skill, and one test checks both. Drawback: Claude Code clones the whole Git-eze
  repo to install the plugin (a few MB today), and anyone who can install it can read the app's source (already
  true for anyone who can download its releases through gh).
- **B. A separate repo, e.g. `Rix-Group/git-eze-plugin`.** Example: a tiny, fast clone; the plugin can be shared
  without sharing the app's source. Drawback: every CLI change needs a second PR in another repo, and the drift test
  cannot see both at once; versions drift unless a release job pushes to it.
- **C. No marketplace: the skill comes only from the binary (`git-eze skill install` writes it into
  `~/.claude/skills/git-eze/`).** Example: installing or updating the app updates the skill. Drawback: not a
  plugin as asked (no `claude plugin install`, no enable/disable in `/plugin`), and the app would write into
  Claude's folder.

**Recommendation:** A, because one PR then keeps the CLI and the skill that describes it in step.

**Answer:** "Install from this repo, but we're not going to publish it onto the marketplace." (maintainer,
2026-12-15). The plugin lives under `plugin/` in this repo and is installed straight from it; it is never submitted
to Anthropic's directory or listed in any public catalog. How that install works: "Install path" under the plugin
design. `git-eze-cli skill install` (option C) stays as a fallback.

### D3. In the first version, should command-line changes show up live in open Git-eze windows?

status: applied

**Evidence:** Today the app never re-reads `settings.toml` after start (`ui::app_state::update_settings` only
writes), so a change made from outside is lost at the app's next save. Window and tab commands can only work by
asking the running app. Running `git-eze <path>` while the app is open starts a second app today.

- **A. Yes: settings file watched, plus a local control channel for windows and tabs, and a second launch hands its
  repo to the running app (recommended).** Example: `git-eze-cli theme set light` turns open windows light at
  once; `git-eze-cli tab open C:\repos\x` adds a tab to the front window; double-clicking a second shortcut focuses
  the existing app. Drawback: the most work (phase 4) and a new local endpoint to keep secure (analysis above).
- **B. Settings watcher only; no window or tab commands in v1.** Example: theme and pins change live; `tab open` does
  not exist yet; a second launch still opens a second app. Drawback: agents cannot open a repo in the user's
  window, which the request names ("open repo, focus tab").
- **C. Neither: the CLI edits files and the app picks them up at its next start.** Example: `theme set light` takes
  effect after restarting Git-eze. Drawback: surprising, and the running app overwrites the change when it next
  saves settings.

**Recommendation:** A, because "manage git-eze" from an agent mostly means the window the user is looking at, and
the watcher alone fixes a real overwrite bug.

**Answer:** A, yes fully: the settings watcher, the local control channel, window and tab commands, and the
single-instance handoff (maintainer, 2026-12-15). The overwrite bug (the app never re-reads `settings.toml`) is
fixed in phase 1, before the first CLI command writes that file.

### D4. Which command groups should the first release of the CLI include?

status: applied

**Evidence:** The request says "a CLI for everything"; the table above has about 35 groups. Settings, repos and the
everyday git actions reuse typed functions that already exist (`app::settings`, `git::ops`, `git::branch_ops`);
interactive rebase, folder views, GitHub and updates need more argument design and fakes (phase 3).

- **A. Everything in the table, delivered over phases 1 to 4, released together (recommended).** Example: the first
  release can stage, commit, rebase, open a folder view and list PRs from the terminal. Drawback: the first release
  comes later (all of phases 1 to 6).
- **B. Ship after phase 2: settings, repos, theme, status, staging, commit, branches, tags, remotes, stash,
  fetch/pull/push, undo/redo; the rest follows.** Example: an agent can change settings and do everyday git work in
  the first release; `pr list` says "not in this version". Drawback: the plugin's skill has a partial command list
  for a while, and "everything" waits.
- **C. App management only first (settings, theme, accounts, repos, windows, tabs); git actions later.** Example:
  `git-eze-cli theme set light` works; for git work the agent keeps using plain `git`. Drawback: the agent's git
  actions miss the app's safety (undo past a push refused, confirmations, the command log).

**Recommendation:** A, because the phases already land in order and the CLI's value to agents is the app's safer git
actions, not only its settings.

**Answer:** A, everything, released together (maintainer, 2026-12-15).
