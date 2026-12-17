# AI assistance through provider CLIs (Claude CLI first)

status: in progress (2026-12-16). A0-A8 built on `phase/23a-ai`, GUI included (see "Progress"); screenshots owed. D1-D7 answered (2026-12-15); D8-D10 open, the recommended option built.
branch: `plan/ai-assist` holds this plan; the build is one branch per phase, `phase/23<letter>-ai-<name>` (first: `phase/23a-ai`, on `phase/22a-cli`), stacked on
whatever `develop` holds when it starts (phase 14, release, is in flight on `phase/14a-release`).
supersedes: nothing. Builds on `plans/git-eze.md` (Runner/CommandLog, D15 accounts per repo, josh as a program).

## Why (the maintainer's direction)

> "a follow up plan to implement the claude CLI. To be able to use it for generating commit messages, or resolving
> merge conflicts, and consider other places the claude CLI would be useful. We should design these AI features to
> be ready for future providers, and for claude the ability to set which subscription/working dir to use, and like
> other things, be able to have it per repo as well as have a default one to use." (maintainer, 2026-12-15)

The positive case for doing it through the user's own `claude` program, exactly as git work runs the user's `git`
and GitHub work the user's `gh`: the app holds no key and no login, the user's subscription (or API key) is used as
they already set it up, every call is a logged argument vector anyone can paste into a terminal, and a new provider
is one more program behind the same trait.

The honest counter-weight, and how the plan keeps the invariants:

- **It sends the user's code off the machine.** Today the app's only network of its own is author pictures, and
  nothing reads file contents for anyone. The plan keeps the network inside the child program (as with `git`/`gh`),
  shows exactly what will be sent before it is sent (a preview the user confirms), keeps it off until switched on
  only once a signed-in provider is found, behind a global and a per-repository off switch and a one-time notice
  (D1), never sends ignored, binary, oversized or secret-looking files, and
  never logs the content (`rulebook/network-and-privacy.md`: "Never log ... the user's file contents").
- **An agentic CLI can edit files and run commands.** Every call runs with no tools at all (`--tools ""`),
  `--permission-mode dontAsk`, no session saved, user/project settings, hooks and MCP servers not loaded, in a
  neutral working folder by default. The provider only ever returns text/JSON; **the app** writes, through the
  existing typed writes, after the user accepts. That keeps "Never edit git's pointers or staging area" true.
- **It costs the user money or quota.** Calls run only on a user action (never in the background), with a timeout,
  Cancel, and the reported cost shown when the provider reports one.

## Progress

Branch `phase/23a-ai` (worktree `C:\repos\Git-eze-ai1`, from `phase/22a-cli`), pushed. Gates green after each
step (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`).

- **A0 done** (`9220d59`): AGENTS non-negotiable, `rulebook/network-and-privacy.md` "AI assistance through provider
  programs", `rulebook/git-integration.md`, `claude` in the `issues/` scope, glossary rows. One change from the
  plan's argv: `--safe-mode` (documented: no CLAUDE.md, skills, plugins, hooks or MCP) instead of
  `--setting-sources ""` (an empty value is not documented), dropped only for the repository-folder opt-in (D4).
- **A1, A3 core, A4 core done** (`59a77f5`): `src/ai/` (`Profile`, `AiSettings`, `RepoAi`, `profile_for`,
  `ready`), `ai::claude::{args, model}`, `Runner::run_piped` (stdin in, lines out, logs argv and `[stdin: N
  bytes]` only), `ai::locate`, `ai::fake::FakeClaude`, `ai::context` + `ai::secrets` (privacy filter),
  `ai::tasks::commit_message`; CLI `ai status`, `ai commit-message` (sends only with `--yes`, D9).
- **A3 / A4 UI done** (`7e7326f`): "Write with AI" in the commit box (`Ctrl+Alt+M`, palette), preview "Send to
  Claude?" the first time and whenever a secret was held back, the one-time notice (D1), progress banner with
  Cancel, the answer fills the box; cost for API-key sign-ins only (D6).
- **A2 done** (`c69264f`): Settings > General "AI assistance" switch with the sign-in status as its hint; "More
  options" (message style, default account, repository-folder opt-in with its warning, Add account / Use a
  folder); "Do it yourself" commands behind a further closed disclosure (`ai::manual::steps`, matched against
  `docs/ai-accounts.md` by a test); Settings > Repository "AI for this repository".
- **A5 done** (`d390083`): conflict view "Suggest with AI", per-card "Suggested" + Accept, "Resolve all with AI"
  with one confirm showing the combined file; CLI `ai conflict PATH [--save]`.
- **A6-A8 done** (`0d3de89`, skill `0146919`): tasks and CLI commands for explain-error, pr-text, explain,
  summarize, branch-name, stash-message, rebase-plan and review (each sends only with `--yes`); GUI: "Explain" on
  the error banner, palette "Review staged changes with AI" and "Explain this commit with AI".
- **A6-A8 GUI done** (`5ca303a`, `fd5d43e`, `6956526`, docs `8509451`): a shared AI row for dialogs and panes
  (`ui/workspace/ai_assist.rs`: inline "Send to Claude?" with "Show full text", "Asking Claude…" with Cancel; the
  answer only fills fields, the dialog's own button writes). "Write with AI" in Start a pull request (title and
  description) and in Stash with message; "Suggest names" in Create branch (valid names as buttons that fill the
  box); "Suggest a plan with AI" in the rebase list (the plan shows with reasons until "Use this plan", which only
  rearranges the list; a suggested drop stays a pick); palette "Write release notes with AI" (after the selected
  commit, else the latest tag); the commit box streams Claude's text greyed until "Use this message"
  (`Ctrl/Cmd+Alt+Enter`) or "Discard"; the commit preview gained "Show full text". All hidden when AI is off or
  `claude` is missing (D8), the palette's `ai-` commands included. Tests: `apply_plan`, the streamed draft against
  `FakeClaude`, the preview text.
- **Verified**: the app was started with throwaway `GIT_EZE_*` folders under the scratchpad after A4, A2, A6-A8 and
  the A6-A8 GUI (the last with the fake `claude` first on `PATH`); it opened and stayed responsive, and nothing was
  written to the real data folder. Gates green on the last GUI commit. **Owed**: screenshots of every AI screen
  (commit box button, streamed draft, previews with "Show full text", the PR / branch / stash rows, the rebase
  plan, release notes, settings rows, conflict cards) in dark and light, and a click-through of each: PrintWindow
  returned a black client area and input injection was refused (screen locked); a real call by the maintainer (no
  model was called by any test or check).
- **Fixtures (D10)**: `stream-subscription.jsonl` and `auth-status-subscription.json` are recorded (2026-12-16).
  The other five streams were rewritten on `next/0.1.2` to the recorded events' exact field names, order and types
  (`src/ai/claude/fixtures/README.md` says which and why). **Proof owed:** a real recording of a rate-limit retry,
  a budget stop, a signed-out run and a reply with no structured output, on the maintainer's own `claude` (an
  agent may not spend the subscription).

## Goals

1. AI features appear when a signed-in provider is found (D1). Settings has an "AI assistance" section with a global off switch: providers found on this machine, named **AI profiles** (provider +
   account folder + model + working-folder policy), a default profile, and an off switch. With no provider installed
   every AI entry point is hidden or greyed with "Install Claude Code" / "Sign in" and the next step, like josh.
2. A repository can override the default profile or turn AI off for itself (`RepoPrefs::ai`), mirroring
   `RepoPrefs::gh_account` (D15).
3. A second Claude account is a config folder of its own (`CLAUDE_CONFIG_DIR`), signed in by the user in a terminal
   the app opens (`claude auth login`), exactly as D15 does for gh (D5). The app reads sign-in status only. An
   existing CLI-signed folder can be chosen under "Advanced".
4. **Commit message**: one button in the commit box writes a subject and body from the staged diff, in the repo's
   own style (or Conventional Commits), which the user edits before committing.
5. **Conflict help**: in the conflict view, "Suggest a resolution" proposes text per conflict hunk, shown as a diff
   against ours/theirs; nothing is written until the user accepts each hunk (or all), then saved through the
   existing `Conflict::save_resolution`; "Resolve all with AI" fills every hunk and saves after one confirm
   showing the combined result (D2).
6. Further features, all in the first release (D3): PR title/description, explain a commit or diff, summarise a
   range (release notes), explain a failed git command, branch name and stash message suggestions, rebase plan
   suggestions, review before commit.
7. Every call is in the command log (argv, exit code, duration, cost), never the prompt content; streams progress
   where the feature benefits; has Cancel and a timeout; failures say what happened in plain words.
8. Tests make no AI calls: a fake provider program (`ai::fake::FakeClaude`, like `FakeGh`/`FakeJosh`) and recorded
   fixtures of each CLI's JSON.

Out of scope for this plan: chat panels, an agent that runs git itself, background or automatic calls, any HTTP
client of our own to an AI API, storing keys.

## Decisions (made, within the rules already written)

- **Providers are programs run through `Runner`**, argv only, logged, never a shell; one `ai::Provider` trait,
  `ClaudeCli` the first implementation. No AI SDK crate, no HTTP of our own.
- **No credential is read, stored or passed.** The app never sets `ANTHROPIC_API_KEY` or `CLAUDE_CODE_OAUTH_TOKEN`;
  whatever the user's environment and the CLI's own login provide is used. (A user who has `ANTHROPIC_API_KEY` set
  is billed by key: the CLI docs say "In non-interactive mode (`-p`), the key is always used when present". The
  profile screen says which one `claude auth status` reports.)
- **The provider never gets tools.** Inputs go in on stdin; outputs come back as JSON validated by a schema and
  parsed by a pure parser. The app does every write.
- **Nothing runs without a user action.** The first time anything would be sent, a one-time notice says what is
  sent (D1); the "what will be sent" preview is available on every call and shown whenever something was skipped as
  a secret.
- **Structured output everywhere**: each feature has a JSON Schema (`--json-schema` for Claude, `--output-schema`
  for Codex) and a pure `parse_<feature>` with fixture tests.

## Maintainer decisions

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

## Orientation (facts this plan rests on)

### The Claude CLI (2.1.346 on this machine; sources read 2026-12-15)

- `claude -p` ("print") runs once and exits; non-zero exit on failure, but "When a failure happens inside the run,
  such as missing authentication, Claude Code prints the failure as the result on stdout" so the JSON's `is_error`
  must be checked, not only the exit code. (code.claude.com/docs/en/headless)
- `--output-format text|json|stream-json`; `json` is one result object with `result`, `session_id`, usage, and
  `total_cost_usd`; with `--json-schema <schema>` the answer is in `structured_output`, and "If a run ends without
  valid structured output ... the response has no `structured_output` field" (headless docs). `stream-json` needs
  `--verbose`; `--include-partial-messages` adds `stream_event` text deltas; find the `result` message by `type`.
  `system/api_retry` events carry `error` categories (`authentication_failed`, `rate_limit`, `billing_error`, ...),
  which map to our error states.
- **Stdin**: "Non-interactive mode reads stdin"; piped stdin is capped at 10 MB, past which it "exits with a clear
  error". So prompts go in through `Runner::run_with_input`, never as an argument (Windows argv length, and process
  listings show argv).
- **Tools**: `--tools ""` makes no built-in tool available; `--allowedTools`/`--disallowedTools` take permission-rule
  syntax; `--permission-mode` choices `acceptEdits, auto, bypassPermissions, manual, dontAsk, plan`; `dontAsk`
  denies anything that would prompt. `--restricted` removes code-running tools and ignores user/project/local
  settings. (`claude -p --help`)
- **Settings and safety**: without `--bare` a project's hooks and `.mcp.json` run even untrusted (see D4).
  `--setting-sources` picks which of user/project/local load; `--strict-mcp-config` with no `--mcp-config` loads no
  MCP servers; `--safe-mode` disables CLAUDE.md, skills, plugins, hooks and MCP; `--no-session-persistence` saves
  nothing; `--disable-slash-commands`. `--bare` skips OAuth/keychain, so it only suits API-key users.
- **Account**: `CLAUDE_CONFIG_DIR` selects the config folder (credentials, settings, history); widely used for one
  folder per account (dev.to, 2026; github.com/anthropics/claude-code/issues/24963); the env-vars page lists it as a
  path variable. `claude auth status` prints JSON by default (`--json`), `claude auth login [--claudeai|--console|
  --sso|--email]`. `ANTHROPIC_API_KEY` in the environment overrides a subscription in `-p` (env-vars page).
- **Model and effort**: `--model <alias|full name>` (aliases such as `sonnet`, `opus`), `--fallback-model`,
  `--effort low..max`, `--max-budget-usd`.
- **Timeouts and cancel**: `API_TIMEOUT_MS` limits time to response headers (default 10 min). SIGTERM exits 143 and
  records no result; SIGINT ends the turn. The app's own wall-clock timeout and Cancel kill the child through
  `Runner` (the existing cancel path in `run_streaming`), which is fine because no session is kept.
- **Nonessential traffic**: `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1` turns off the CLI's auto-update,
  telemetry and error reports for our calls; the plan sets it (the user's interactive `claude` is unaffected).

### Other provider CLIs (design only)

- **OpenAI Codex CLI** (`codex-cli 0.177.4` on this machine, `codex exec --help`): `codex exec` non-interactive,
  `--json` event stream, `--output-schema <FILE>`, `-o/--output-last-message <FILE>`, `-s/--sandbox` (read-only
  mode exists), `-m` model, `-C/--cd`, `--add-dir`, `--ephemeral`, `--ignore-user-config`, `--skip-git-repo-check`.
  Account folder: `CODEX_HOME` (its documented config home; verify when building). Sign-in: `codex login`.
- **Gemini CLI** (not installed here; from its README, verify when building): `gemini -p` non-interactive,
  `--output-format json`, `-m` model; config folder under `~/.gemini`. Sign-in through its own login.
- All three share: a program, a non-interactive flag, stdin or a prompt arg, a JSON result, a model flag, a
  sandbox/tool switch, a config folder env var, and a login subcommand. That is the trait below.

### Git-eze code this builds on

- `git::runner::Runner` (`run`, `run_with_input`, `run_streaming`, cancel, `CommandLog`, `display_command`).
- `app::settings::Settings` and `RepoPrefs` (`repos: BTreeMap<String, RepoPrefs>`, `gh_account: Option<GhAccount>`),
  saved via `app_state::update_settings`.
- `github::accounts` (D15: `gh-accounts/<n>` folders, terminal sign-in, logins read only) is the pattern for
  `ai::accounts`.
- `josh::locate` (app tools folder then `PATH`) and the "install / not found" UI in `ui/workspace/folders.rs` are the
  pattern for `ai::locate` and the greyed entry points.
- `git::conflict::{Doc, Hunk, Choice, Conflict::save_resolution}` and `ui/workspace/conflicts.rs` for conflict help.
- `github::fake::FakeGh` and `josh::fake::FakeJosh` for `ai::fake::FakeClaude`.

## In and out of scope

- In: the trait, Claude CLI, profiles, per-repo override, accounts per folder, the features in "Features".
- Out: our own HTTP client to any AI API (would be the app's own network and need keys); storing or passing keys;
  letting the provider run tools or git; background/automatic calls (cost and privacy); chat UI (a terminal
  `claude` does that better); Codex and Gemini implementations (designed for, built only when asked).

## Components

### `src/ai/` (new module)

```rust
pub enum ProviderKind { ClaudeCli, CodexCli /* later */, GeminiCli /* later */ }

pub struct Profile {            // in Settings, by id
    pub id: String,             // "default", "work"
    pub name: String,           // shown
    pub provider: ProviderKind,
    pub account_dir: Option<PathBuf>, // CLAUDE_CONFIG_DIR / CODEX_HOME; None = the user's own
    pub model: Option<String>,        // None = provider default
    pub effort: Option<String>,
    pub workdir: WorkdirPolicy,       // AppFolder (default) | Repository: opt-in with a warning that the
                                      // repo's own Claude hooks and tools may run (D4)
    pub max_cost_usd: Option<f64>,    // D6: applied and shown only for API-key / console sign-ins
    pub timeout_secs: u32,            // default 120
}

pub struct Request<'a> { pub task: Task, pub system: &'a str, pub input: &'a [u8], pub schema: &'a str }
pub enum Task { CommitMessage, ConflictHunks, ExplainError, PrText, ExplainDiff, RangeSummary, BranchName, StashMessage, RebasePlan, Review }

pub enum Event { Started, Text(String), Retrying { attempt: u32, reason: ErrorKind }, Done(Outcome) }
pub struct Outcome { pub json: serde_json::Value, pub cost_usd: Option<f64>, pub model: Option<String>, pub duration_ms: u64 }
pub enum ErrorKind { NotInstalled, SignedOut, RateLimited, Billing, Refused, NoStructuredOutput, Timeout, Cancelled, InputTooLarge, Other(String) }

pub trait Provider: Send + Sync {
    fn kind(&self) -> ProviderKind;
    fn version(&self) -> Result<String, AiError>;         // `claude --version`
    fn status(&self) -> Result<SignIn, AiError>;           // `claude auth status --json`: account/plan only
    fn login_command(&self) -> Vec<OsString>;              // for the terminal, never run hidden
    fn run(&self, req: &Request, on_event: &mut dyn FnMut(Event), cancel: &Cancel) -> Result<Outcome, AiError>;
}
```

- `ai/claude/args.rs`: pure argv builder. A call is:
  `claude -p --output-format stream-json --verbose --include-partial-messages --json-schema <schema> --tools ""
  --permission-mode dontAsk --no-session-persistence --setting-sources "" --strict-mcp-config
  --disable-slash-commands --system-prompt <task prompt> [--model m] [--effort e] [--max-budget-usd n]`, input on
  stdin, env `CLAUDE_CONFIG_DIR` (when the profile has one) and `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`, cwd per
  `WorkdirPolicy`. Each flag is checked against `--help` of the installed version at build time (some, such as
  `--setting-sources ""`, must be verified to accept empty); flags a version lacks are dropped by a version table,
  not guessed.
- `ai/claude/model.rs`: pure parsers for `auth status` JSON, the `result` object, `stream-json` lines
  (`stream_event` text deltas, `system/api_retry`, `result`), with recorded fixtures in `ai/claude/fixtures/`.
- `ai/locate.rs`: settings path, then `PATH` (`claude`, `claude.exe`, `claude.cmd` on Windows).
- `ai/accounts.rs`: folders `<data>/ai-accounts/<provider>/<n>`; "Add account" opens a terminal (the same helper as
  gh login, `1a107d9`) with the env var set and `claude auth login`; reads status only (D5).
- `ai/context.rs`: builds each feature's input from typed git reads and applies the privacy filter (below). Pure
  where possible: `fn filter(files: &[FileDiff], limits: &Limits) -> (Vec<FileDiff>, Vec<Skipped>)`.
- `ai/tasks/*.rs`: one per feature: its system prompt (a `const`), its JSON Schema (a `const`), its input builder and
  `parse_<task>(&Value) -> Result<T, AiError>`.
- `ai/fake.rs`: `FakeClaude`, a script like `FakeGh` that records argv, env and stdin to a file and replays a chosen
  fixture (success, `is_error`, no `structured_output`, retry then success, sleep for timeout, exit 143).

### Privacy filter (in `ai::context`, shared by every feature)

- Only tracked or staged content; paths matched by `git check-ignore` never go.
- Skipped, and listed as skipped in the preview: binary (`looks_binary`), LFS pointers, files over 256 KB of diff,
  generated lockfiles over 50 KB (replaced by "lockfile changed: N lines"), and secret-looking paths and content:
  `.env*`, `*.pem`, `*.key`, `id_rsa*`, `*.p12`, `credentials*`, `*.kdbx`, and lines matching common token shapes
  (`-----BEGIN .*PRIVATE KEY-----`, `AKIA[0-9A-Z]{16}`, `ghp_`/`github_pat_`, `sk-`, `xox[bp]-`). A pure, fixture-
  tested `secrets::scan`.
- A total cap per call (default 200 KB, under the CLI's 10 MB stdin cap); past it, largest files are summarised to
  their stat line first.
- The preview ("What will be sent to Claude (work profile)"): file list with sizes, the skipped list with reasons,
  the commit subjects included, and a "Show full text" expander. Shown on the first call per repo and whenever
  something was skipped for secrets. The one-time notice (D1) sets `AiSettings::notice_seen`.

### Settings

```rust
pub struct AiSettings { pub enabled: bool /* D1: default true; features show only when signed in */, pub notice_seen: bool, pub profiles: Vec<ai::Profile>, pub default_profile: Option<String>,
                        pub claude_path: Option<PathBuf>, pub conventional_commits: bool }
pub struct RepoAi { pub mode: RepoAiMode /* Default | Off | Profile(String) */, pub preview_seen: bool,
                    pub conventional_commits: Option<bool> }
```

`Settings::ai: AiSettings` and `RepoPrefs::ai: RepoAi`, both `#[serde(default)]` so old files load. Resolution is one
pure function, `ai::profile_for(settings, repo_key) -> Resolved { Off(Reason) | Profile(&Profile) }`, used by every
entry point and tested.

### UI

- Settings: "AI assistance" section (switch, profiles list with provider, account, model, folder, cost cap; Add
  account; status line from `auth status`). Repository settings: "AI for this repository: Default (Claude, personal)
  / Off / <profile>". All words in `ui/strings.rs`; every control keyboard reachable; destructive (remove profile,
  delete account folder) confirmed.
- Entry points per feature (below), each a command in `ui::keymap::commands` so it appears in the palette.
- Running state: the button becomes a spinner with Cancel; streamed text appears greyed in place (commit box) or in
  a small panel; on `Done` it is replaced by the parsed result. Errors show in the existing error banner with the
  next step ("Sign in to Claude" opens the terminal; "Rate limited, try again later"; "Claude did not return a
  usable answer"). Uses `Workspace::run_long` for cancel.
- Command log: `claude -p ... --json-schema <schema> [stdin: 14 KB]`, exit, duration, and cost for API-key sign-ins
  (D6; the sign-in type comes from `claude auth status`). The stdin content and the
  streamed text are never logged.

## Features (value, inputs, output, entry, risks)

1. **Commit message** (P1). Value: the most frequent action. Inputs: filtered `git diff --staged`, `git diff --staged
   --stat`, last 20 subjects on the branch (`git log --format=%s -20`), branch name, the conventional switch, any
   text already in the box ("refine this"). Output schema: `{subject: string<=72, body: string, type?: string,
   scope?: string}`. Entry: a sparkle button in the commit box and `Ctrl+Alt+M`; replaces only an empty box,
   otherwise asks. Risks: a confident wrong description; mitigated by the user editing before commit, never auto-
   commit.
2. **Conflict hunks** (P1). Value: the hardest everyday job. Inputs per file: the base/ours/theirs text of each
   conflict hunk with 20 lines of context (from `Doc::hunks`), the two branch names and the subjects of the commits
   on each side touching the file. Output: `{hunks: [{index, resolution: string, confidence: "high"|"low",
   explanation}]}`. Entry: "Suggest" on each hunk and "Suggest for file" in `conflicts.rs`; result shown as a diff
   against ours and theirs; Accept writes into the result pane; "Resolve all with AI" fills every hunk and saves
   after one confirm showing the combined result (D2). Risks: subtle semantic errors; low
   confidence is highlighted; binary and huge files are refused.
3. **Explain a git error** (first release, D3). Inputs: the failed `LogEntry` (argv, exit code, stderr; stderr is git's
   text, not file content) and the repo state (branch, in-progress op). Output: `{explanation, steps: [string],
   command?: string}`; a suggested command is shown, never run. Entry: "Explain" on the error banner and in the log.
   Risk: low.
4. **PR title and description** (P2). Inputs: `git log base..head` subjects and bodies, filtered diff stat (and diff
   up to the cap), the repo's PR template if present. Output `{title, body}`. Entry: the "Start a pull request"
   dialog fills the fields; created through `gh` as today.
5. **Explain a commit or diff** (P2). Inputs: one commit's message and filtered diff. Output `{summary, points:
   [string]}`. Entry: commit detail pane, right-click.
6. **Summarise a range / release notes** (P2). Inputs: subjects and bodies `A..B`, no diffs by default. Output
   `{sections: [{title, items: [string]}]}`, copied as Markdown. Entry: select two commits, right-click.
7. **Branch name** (P3). Inputs: the user's sentence, existing branch prefixes. Output `{names: [string]}` validated
   by `git check-ref-format`. Entry: create branch dialog.
8. **Stash message** (P3). Inputs: `git diff --stat` and a short diff. Output `{message}`. Entry: stash dialog.
9. **Rebase plan** (P3). Inputs: the commits in the interactive rebase list (subjects, stats). Output
   `{steps: [{oid, action: pick|squash|fixup|reword|drop, message?}]}` applied to the list in `rebase.rs` UI for the
   user to review; actions limited to the list's own. Risk: drop suggestions; never pre-selected.
10. **Review before commit** (P3). Inputs: staged filtered diff. Output `{findings: [{path, line?, severity,
    message}]}` listed beside the diff. Risk: noise; off unless asked.

## Rules to amend (D7 answered "Adopt as written": applied in phase A0)

In `AGENTS.md`, non-negotiables, replace the first bullet's first two sentences with:

> - **No login, no tokens.** Git work runs the user's `git`; GitHub work runs the user's `gh`; AI work runs the
>   user's own AI command-line program (Claude Code's `claude` first). Nothing reads, stores or passes a credential:
>   each program signs in itself, in a terminal, and the app reads only who is signed in.

and after "Anything else that needs the network goes through `git` or `gh`." add:

> AI assistance (maintainer's request, 2026-12-15) runs the user's AI program through `Runner` with no tools, on a
> user action only; it shows when a signed-in provider is found, says once what is sent, can be turned off
> globally and per repository, and never sends ignored, binary or secret-looking files.

In `rulebook/network-and-privacy.md`, add a bullet "**AI assistance through provider programs**" holding the full
text of "Privacy filter", the argv safety flags, the account folders (`ai-accounts/<provider>/<n>`,
`CLAUDE_CONFIG_DIR`), "never set `ANTHROPIC_API_KEY`", the preview, and "Tests make no AI calls (`ai::fake`)"; and
extend "Never log a credential, a token or the user's file contents" with "or a prompt or AI answer". In
`rulebook/git-integration.md`: "An AI suggestion is written only by the app's typed writes after the user accepts
it". Add `claude` to `issues/` scope list ("Faults in something we depend on"). `GLOSSARY.md`: AI profile, provider,
account folder, suggestion, preview (what will be sent).

## Phases

Each phase: gates (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`), the app run with
throwaway `GIT_EZE_*` dirs and looked at in both themes, the plan updated with the SHA.

- **A0. Rules and glossary** (D7 answered). Apply "Rules to amend", glossary rows. Proof: docs only, reviewed.
- **A1. `ai` core and Claude CLI, no UI features.** `ai::{Provider, Profile, Request, Event, Outcome, ErrorKind}`,
  `ai::claude::{args, model}`, `ai::locate`, `ai::fake::FakeClaude`, `ai::profile_for`, `Settings::ai`,
  `RepoPrefs::ai`. Proof: argv tests (no tools, dontAsk, no session, env var only when set, stdin not argv);
  parsers on recorded fixtures (`result` ok, `is_error`, missing `structured_output`, `api_retry` rate limit,
  partial deltas); FakeClaude flows for success, timeout (killed, `Timeout`), Cancel (`Cancelled`), exit 143,
  input over cap refused before spawning; command log holds argv and size, never stdin; old settings file loads.
  Fixtures are recorded once by the maintainer (or an agent with permission) with a trivial prompt, then
  scrubbed of ids; no test calls the real CLI.
- **A2. Settings UI, accounts, status.** Settings section, repository override, Add account terminal, `auth status`
  read, greyed "Install Claude Code" / "Sign in" states. Proof: `profile_for` table tests (global off, repo off,
  repo profile, missing profile falls back with a note); FakeClaude `auth status` signed in/out; screenshots of
  every state, both themes.
  **Do it yourself panel** (maintainer's request, 2026-12-15: "have the commands for doing claude manually e.g.,
  setting up a folder, doing the required env var settings, and how to login."): beside every "Add Claude account"
  button, a panel shows the exact commands for this OS, each with a Copy button, built by one pure function per
  shell, `ai::manual::steps(shell: Shell, folder: &Path) -> Vec<Step>` (`Shell::{PowerShell, Cmd, Bash, Zsh}`;
  Windows shows PowerShell and cmd, macOS zsh and bash, Linux bash and zsh). Words in `ui/strings.rs`, command
  text from the function. The panel links to `docs/ai-accounts.md`. Proof: one test per shell asserting the exact
  text (paths with spaces quoted; the folder from the same function "Add account" uses), and a test that the
  docs page's command blocks match `steps` output for a sample folder, so the two cannot drift.
- **A3. Privacy filter and preview.** `ai::context`, `secrets::scan`, limits, the preview dialog. Proof: fixtures of
  each skip reason (ignored, binary, LFS pointer, lockfile, `.env`, a PEM block in a `.rs` file, oversize); the
  preview lists them; FakeClaude asserts the skipped content never reached stdin.
- **A4. Commit message.** Task, schema, parser, commit-box button, streaming into the box, Cancel. Proof: parser
  fixtures (conventional and not, subject over 72 trimmed, missing body); FakeClaude end to end on a temp repo:
  staged diff in stdin, last subjects in stdin, the box filled, nothing committed; run and looked at.
- **A5. Conflict hunks.** Task, per-hunk UI, accept into result pane (D2). Proof: parser fixtures (index out of
  range rejected, fewer hunks than asked), temp-repo conflict built by `testutil`, FakeClaude suggestion accepted
  for hunk 1 only, file unchanged until Save, then `save_resolution` result checked; binary conflict refused.
- **A6. Explain a git error.** Proof: parser fixtures; a failing command in a temp repo, Explain shows the
  steps, the suggested command is not run.
- **A7. PR text, explain commit, range summary.** One task each, as above. Proof per task: parser fixtures and one
  FakeClaude flow; PR dialog fields filled, PR created only through the existing `gh` path with FakeGh.
- **A8. Branch name, stash message, rebase plan, review.** Proof as A7; rebase plan never pre-selects `drop`.
- **A9 (design-ready only, not in the first release; D3). Second provider.** `ai::codex` behind the same trait (`codex exec --json --output-schema
  <file> -s read-only --ephemeral -C <dir>`, `CODEX_HOME`). Proof: argv and parser fixtures, `FakeCodex`.

All of A0-A8 land before release (D3); A9 is not built. Joins: A1 owns the `FakeClaude` script and the fixture format that A3-A8 reuse; A3 owns `Limits` and the preview
that A4-A8 call. A4 and A5 can be built side by side after A3.

## Docs: doing it by hand (`docs/ai-accounts.md`, written in A2)

The same text as the "Do it yourself" panel, one section per shell, each step a copyable block:

1. **Create the account's folder**: PowerShell `New-Item -ItemType Directory -Force "$env:APPDATA\Git-eze\ai-accounts\claude\2"`;
   cmd `mkdir "%APPDATA%\Git-eze\ai-accounts\claude\2"`; bash/zsh `mkdir -p "<data>/ai-accounts/claude/2"` (the
   panel fills in the real data folder; any folder works).
2. **Point Claude at it for this shell**: PowerShell `$env:CLAUDE_CONFIG_DIR = "<folder>"`; cmd `set
   "CLAUDE_CONFIG_DIR=<folder>"`; bash/zsh `export CLAUDE_CONFIG_DIR="<folder>"`. To make it last (only if this
   account should be the terminal's default): Windows `setx CLAUDE_CONFIG_DIR "<folder>"` (new shells only);
   bash/zsh a line `export CLAUDE_CONFIG_DIR="<folder>"` in `~/.bashrc` / `~/.zshrc`. Git-eze itself never needs
   it set: it passes the folder per call.
3. **Sign in**: `claude auth login --claudeai` (a Claude subscription) or `claude auth login --console` (API billing
   through the Anthropic Console); add `--sso` for SSO. The browser opens; the token stays in that folder / the
   system store, never seen by Git-eze.
4. **Check it**: `claude auth status` (JSON: the account and how it is billed).
5. **Use it in Git-eze**: Settings > AI assistance > Add profile > Account > "Use an existing folder..." (advanced,
   D5), pick the folder; the profile shows the account from `claude auth status`. Then pick that profile as the
   default or for one repository (Repository settings > AI for this repository).

## Cross-cut

- Runtime: the child is short-lived; one call at a time per window (a second request cancels or queues, shown).
- Contracts: settings file gains `ai` tables, defaulted; older app versions ignore unknown keys (serde default).
- Secrets: none move; the app never sees a key. `CLAUDE_CONFIG_DIR` folders hold the CLI's own credentials,
  removable from the app with a confirm.
- Existing state: nothing changes until the user turns AI on.
- Docs: README "AI assistance (optional)" linking `docs/ai-accounts.md`; `git-eze-git-integration` skill notes for `ai::context`; a new
  `git-eze-ai` skill once A4 lands (prompt/schema reasoning, the safety flags and why).
- Platforms: Windows `claude.cmd`/`.exe` lookup and killing the process tree on cancel; macOS and Linux as gh.

## Test steps the maintainer can run

1. No Claude installed (rename it off `PATH`): Settings shows "Claude Code not found" with the install link; the
   commit box button is greyed with a tooltip; everything else works.
2. Claude installed and signed in: AI buttons appear; the first click shows the one-time notice of what is sent
   (D1). Turning the global switch off hides them.
3. Stage a change in a test repo, click "AI message": the preview lists the files; confirm; the message
   streams in; edit and commit normally. The command log shows `claude -p ...` with its cost, not the diff.
4. Stage a `.env` with a fake key: the preview lists it as skipped "looks like a secret".
5. Add a second account (Add account...): a terminal runs `claude auth login`; afterwards the profile shows that
   account; set it for one repo only; the other repo still uses the default.
6. Turn AI off for one repo: its buttons grey out; another repo still works.
7. Make a conflict (`git merge` two branches editing one line): "Suggest" on the hunk shows a diff; Accept fills the
   result pane; the file on disk is unchanged until Save.
8. "Resolve all with AI" on a 3-hunk conflict: one confirm shows the combined file; after it the file is saved
   and can be undone through the conflict flow. With a profile set to the repo folder, the warning about the repo's
   own Claude hooks shows (D4). With a subscription, no cost shows; with an API key, cost shows (D6).
9. Click Cancel during a call: it stops at once, nothing is written. Unplug the network: a plain-words error.
10. Not regressed: commit, conflict, PR flows work exactly as before with AI off.
