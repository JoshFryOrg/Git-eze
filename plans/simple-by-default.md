# Simple by default: easy to use and to configure

status: planned (2026-12-15), nothing built. Decisions D1-D3 are below.
branch: `plan/forges-and-next` holds this plan. Building it means one branch per phase, `phase/18<letter>-simple-<name>`.
priority: this plan comes before the CLI, AI, forge and next-feature plans. Every one of them adds screens, so the
rules here apply to them from the start.

## Why (the maintainer's direction)

> "this is a horrible UX design. We should going forward and now look at how we can make RustyGit simple to use and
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

## The rules (they go into `rulebook/ui.md`, and the `rustygit-ui-and-layout` skill gets the reasoning)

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
- **S2: first launch.** A three-screen welcome:
  1. Open or clone a repo.
  2. Sign in to GitHub, which can be skipped.
  3. Pick a theme.

  Tools found on the machine (git, gh, josh) are checked quietly, and only a missing one is mentioned, with an
  Install button.
- **S3: Settings, simplified.**
  - Groups: General, Appearance, Accounts, Repository, Advanced. Add a search box.
  - Each setting is one line. Explanations become a short tooltip or "Learn more".
  - Advanced holds commit-graph, watcher, josh and update channels.
  - Fix the page jumping on click.
- **S4: the rest of the audit's list**, a phase per few items, highest-ranked first: likely the toolbar overflow,
  the staging panel's header buttons, the conflict resolver's first screen, the josh folder views and the
  Updates page.
- **S5: a usability pass.** Ask someone new to the app to do five tasks: clone, commit, push, open a PR, resolve a
  conflict. Note every hesitation. Fix those and repeat.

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
