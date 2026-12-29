---
area: ai
---

# AI assistance: "a quick way to let AI write the message and resolve the conflicts"

AI help through the user's own `claude` program (commit messages, conflicts, error explanations, PR text, branch
names, stash messages, rebase plans, reviews, release notes). The rules live in `rulebook/network-and-privacy.md`
("AI assistance through provider programs"); the reasoning and workflow in the `git-eze-ai` skill. The plan
`ai-assist` was closed on 2026-12-17 when 0.1.3 shipped A0-A8.

## Decisions

### D1. Should AI features be on or off when someone first installs Git-eze and has Claude Code?

status: answered

**Evidence:** The app today sends no file contents anywhere (`rulebook/network-and-privacy.md`); `gh` features are on
whenever `gh` is signed in (phase 10). Claude Code is installed on this machine (`claude --version` = 2.1.346).

- **A. Off until switched on once, in Settings (recommended).** Example: the commit box shows a faint "AI message"
  button; clicking it opens "Turn on AI assistance? Your staged changes will be sent to Claude using your own
  Claude Code sign-in" with Turn on / Cancel. After that it just works. Drawback: one extra click the first time.
- **B. On whenever a signed-in provider is found.** Example: the button works on first click, showing only the
  preview of what is sent. Drawback: code can leave the machine before the user ever chose AI for this app.
- **C. Off globally and per repository; each repository must be switched on.** Example: a work repo never sends
  anything unless switched on for that repo. Drawback: tedious with many repos.

**Recommendation:** A, because sending code off the machine should be a choice made once, knowingly.

**Answer:** "On if signed in" (maintainer, 2026-12-15): B. AI features appear when a signed-in provider is found. A global off switch (Settings) and the per-repository off switch stay. The first time anything would be sent, a brief one-time notice says what is sent.

### D2. May conflict resolution write the suggested text into the file?

status: answered

**Evidence:** Today a conflict is resolved only by the user's choice in `ui/workspace/conflicts.rs`, saved by
`Conflict::save_resolution` (`src/git/conflict.rs`). A model can produce code that looks right and is wrong.

- **A. Suggest per hunk; the user accepts each into the editor, then saves as today (recommended).** Example: hunk 2
  shows "Suggested" beside Ours/Theirs; Accept puts it in the result pane, which still needs the usual Save / Mark
  resolved. Drawback: several clicks on a file with many hunks.
- **B. Also offer "Accept all suggestions and save" for the whole file, with one confirm.** Example: a 9-hunk
  lockfile conflict is done in one confirm. Drawback: easier to accept a wrong hunk unseen.
- **C. Suggestions are shown read-only and the user types or copies the result.** Example: the suggestion appears as
  a note under the hunk. Drawback: little faster than resolving by hand.

**Recommendation:** A, with B added once A is used for a while, because every written line was seen first.

**Answer:** "It becomes a quick way to let AI resolve the issues." (maintainer, 2026-12-15), read as B: per-hunk suggestions plus "Resolve all with AI", which fills every hunk and saves after one confirm showing the combined result. Undo works through the existing conflict flow.

### D3. Which features should the first release include?

status: answered

**Evidence:** Value and risk per feature in "Features" below. Commit messages and conflicts were asked for by name
(maintainer, 2026-12-15).

- **A. Commit message and conflict help, plus "explain this git error" (recommended).** Example: the three show in
  v1; PR text and release notes follow in later phases. Drawback: PR description waits.
- **B. Only the two asked for.** Example: commit box and conflict view only. Drawback: the error explainer, the
  cheapest and lowest-risk feature, waits.
- **C. All of phase A1-A6 at once before release.** Example: one large release with every entry point. Drawback:
  much more to review and prove before anyone can use any of it.

**Recommendation:** A, because the error explainer reuses the same plumbing and sends almost nothing.

**Answer:** "Everything planned" (maintainer, 2026-12-15): C. A1 to A8 all land before release; A9 (a second provider) stays design-ready only.

### D4. Which folder should Claude run in by default?

status: answered

**Evidence:** The Claude Code docs warn that without `--bare`, `claude -p` "runs the hooks in a project's
`.claude/settings.json` and connects the MCP servers in its `.mcp.json`, even in a folder you've never trusted"
(code.claude.com/docs/en/headless, read 2026-12-15). `--bare` is no answer for a subscription user: it "doesn't use
your claude.ai login" (same page). A cloned repository can carry such files.

- **A. An empty folder of the app's own, with user and project settings not loaded (recommended).** Example:
  Claude starts in `<data>/ai/work`, sees only what the app sends on stdin; a repo's hooks never run. Drawback:
  Claude cannot use the repo's own `CLAUDE.md` style notes.
- **B. The repository folder, per profile, as an opt-in ("Let Claude read this repository's instructions").**
  Example: a repo whose `CLAUDE.md` says "commit subjects are lower case" gets lower-case subjects. Drawback: that
  repo's hooks and MCP servers run on every call.
- **C. Always the repository folder.** Drawback: B's risk for every repository, including freshly cloned strangers'.

**Recommendation:** A as the default with B available per profile, because a cloned repo must never run code just
because the user asked for a commit message.

**Answer:** "Repo folder, opt-in" (maintainer, 2026-12-15): B. The default is the app's empty folder; a profile can opt in to the repository folder, with a warning that the repository's own Claude hooks and tools may run.

### D5. How should a second Claude account (another subscription) be added?

status: answered

**Evidence:** Claude Code keeps its login and settings in one config folder, chosen by `CLAUDE_CONFIG_DIR`; community
guides use one folder per account (dev.to "Claude Code multiple accounts on one machine (2026)"; anthropics/claude-code
issue 24963). `claude auth login` takes `--claudeai` (subscription, default) or `--console` (API billing)
(`claude auth login --help`, 2.1.346). This is the same shape as D15 for gh.

- **A. One folder per account under the app's data folder, signed in by the user in a terminal the app opens
  (recommended).** Example: "Add account..." opens a terminal running `claude auth login` with
  `CLAUDE_CONFIG_DIR=<data>/ai-accounts/claude/2`; the profile then shows "work@example.com (Max)". Drawback: that
  folder has none of the user's own Claude settings or plugins (which A in D4 does not load anyway).
- **B. The user types a path to an existing config folder they made themselves.** Example: point a profile at
  `~/.claude-work`. Drawback: an extra concept to explain; easy to point at the wrong folder.
- **C. Both: app folders by default, "Use an existing folder..." as an advanced option.** Drawback: more UI.

**Recommendation:** C, because it matches D15 and still serves users who already keep a second folder.

**Answer:** "These should be signed in by the user through the claude CLI." (maintainer, 2026-12-15), close to A. The app makes a config folder and opens a terminal running `claude auth login` with `CLAUDE_CONFIG_DIR` set; the app never handles credentials. Pointing at an existing folder stays an advanced option only, and only for a folder signed in through the CLI.

### D6. Should the app show a cost and stop at a spending limit?

status: answered

**Evidence:** `claude -p --output-format json` reports `total_cost_usd` and per-model usage, called "client-side
estimates" that "can differ from your actual bill"; `--max-budget-usd` caps one run (headless docs and `claude -p
--help`, 2026-12-15). For a subscription the figure is notional.

- **A. Show the reported cost in the command log and the result, and pass a per-profile cap (default $0.50 per
  call) (recommended).** Example: "Message written (about $0.01)". Drawback: subscription users see a figure they
  do not pay directly.
- **B. Show nothing about cost.** Drawback: an API-key user cannot see spend.
- **C. Show cost only for profiles signed in by API key.** Drawback: needs `claude auth status` parsed on every call.

**Recommendation:** A, because a cap stops a runaway prompt and the figure is cheap to show.

**Answer:** "Cost for API keys only" (maintainer, 2026-12-15): C. Cost and the per-call cap show only when `claude auth status` reports an API key or console billing; hidden for subscriptions.

### D7. Should the rules be changed as written in "Rules to amend" below?

status: answered

**Evidence:** `AGENTS.md` non-negotiables "No login, no tokens" and "The app's only network of its own is author
pictures ... Anything else that needs the network goes through `git` or `gh`" do not name AI programs;
`rulebook/network-and-privacy.md` says "A new network call of the app's own is the maintainer's decision, asked
first".

- **A. Adopt the wording below as is (recommended).** Drawback: none beyond review time.
- **B. Adopt with changes the maintainer writes into this entry's Answer.** Drawback: one more round.
- **C. Do not allow AI programs.** Example: the plan is dropped. Drawback: the feature asked for is not built.

**Recommendation:** A, because it keeps the network inside a user-installed program, like `gh` and `josh`.

**Answer:** "Adopt as written" (maintainer, 2026-12-15): A. The rule changes land in phase A0.

### D8. When Claude Code is not installed, should "Write with AI" be hidden or shown greyed?

status: answered

**Evidence:** Goal 1 says greyed with "Install Claude Code"; `plans/simple-by-default.md` rules 3 and 4 say show
the one path most people need and no machinery in the main view. Built: hidden when `claude` is not found or AI is
off; a signed-out `claude` shows the button and says "Claude Code is not signed in" on click
(`src/ui/workspace/ai.rs`, `ai_available`).

- **A. Hidden until Claude Code is found (recommended, built).** Example: a user without Claude Code never sees AI
  in the commit box; Settings > General says "Claude Code is not installed." Drawback: the feature is harder to
  discover.
- **B. Greyed with an install hint.** Example: a faint "Write with AI" whose tooltip says "Install Claude Code".
  Drawback: one more control on every commit box for people who will never use it.

**Recommendation:** A, because the simplicity rules put setup at the moment of need, and Settings still says how.

**Answer:** A, hidden (maintainer, 2026-12-16).

### D9. On the command line, should AI commands need `--yes` to send?

status: answered

**Evidence:** The safety rule "the user sees a preview of what will be sent before it is sent"; `rulebook/cli.md`
has no prompts, and exit 3 already means "needs --yes" with `data` saying what happens. Built: `ai commit-message`
and `ai conflict` stop with exit 3 naming the files sent and held back unless `--yes`; `--dry-run` shows the same
with exit 0 (`src/cli/groups/ai.rs`).

- **A. Yes, `--yes` to send (recommended, built).** Example: `git-eze-cli ai commit-message` prints "this sends
  a.txt (115 bytes) to Claude; held back: cfg.ini (looks like a secret: AWS key)" and exits 3. Drawback: scripts
  and agents add `--yes`.
- **B. Send at once; the preview only with `--dry-run`.** Drawback: code leaves the machine without the preview.

**Recommendation:** A, because it is the command line's form of the preview the plan requires.

**Answer:** A, `--yes` to send (maintainer, 2026-12-16).

### D10. Are fixtures built from the documented `stream-json` shapes acceptable until one is recorded?

status: answered

**Evidence:** The brief forbids spending tokens; `src/ai/claude/fixtures/README.md` says which fixtures are real
(`auth status`, recorded and scrubbed) and which are built from code.claude.com/docs/en/headless.

- **A. Keep the built ones; the maintainer records one trivial call later (recommended).** Example: replace
  `stream-ok.jsonl` with a scrubbed recording. Drawback: a field name the docs omit could be wrong until then.
- **B. Record now with a real call.** Drawback: spends tokens, which the brief forbids.

**Recommendation:** A, because the parser only reads documented fields and ignores the rest.

**Answer:** "Test it against my local Claude sub" (maintainer, 2026-12-16): record one trivial call on the maintainer's own signed-in claude, scrub it and replace the built fixtures.

### D11. May the app call a hosted AI service itself, for people without Claude Code?

status: applied

**Evidence:** Until 0.1.6 the app had no HTTP of its own to any AI service, so AI needed `claude` installed.

**Answer:** Yes, and off until set up: "We can offer direct calls out. ... we should be open to how people work."
(maintainer, 2026-12-22). Landed in `src/ai/hosted/`; the rules are in `rulebook/network-and-privacy.md`. Chosen by
the agent, to change if the maintainer prefers: the Anthropic Messages API first; the key in the system's credential
store; Claude Opus 5.6 at medium effort by default, with a $0.50 cap a request; another model may stand in when the
first declines; setting it up makes it the default, and Claude Code's profile stays.

### D12. May the app also use OpenAI's Codex CLI?

status: applied

**Evidence:** The provider was made to be swapped (A9, D3), with one program behind it. `codex` 0.180.0 is an agent with
a shell and no single "no tools" switch.

**Answer:** Yes: "Also add OpenAI's Codex CLI as an option for anything AI related." (maintainer, 2026-12-29, for
0.1.11). Landed in `src/ai/codex/`; how its tools are kept off is in `rulebook/network-and-privacy.md`. Chosen by the
agent, to change if the maintainer prefers:

- It is picked under Settings > AI assistance > More options > "Who answers". Without a pick it answers only where Claude
  Code is not installed and was never asked from here, so nothing starts going to another company by itself.
- It has its own one-time notice, which names OpenAI.
- It uses Codex's own default model, not the one in the user's `config.toml`, which is not read.
- It never runs in the repository folder (D4's opt-in stays Claude Code's), and has no second accounts or spending cap
  (D5, D6): Codex reports no cost and takes no cap.
