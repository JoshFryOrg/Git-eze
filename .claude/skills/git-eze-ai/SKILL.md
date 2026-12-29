---
name: git-eze-ai
description: Use in Git-eze before changing AI assistance (src/ai/, the AI commands in src/cli/groups/ai.rs, src/ui/tab/ai.rs): adding a task, changing what is sent, the claude or codex CLI flags, sign-in folders, or tests that need a provider.
---

last-verified: 2026-12-29

# AI assistance: the reasoning

Rules live in `rulebook/network-and-privacy.md` ("AI assistance through provider programs") and
`rulebook/git-integration.md`; this is the why and the workflow.

## How a call is made

- Three providers: the user's `claude` CLI (`src/ai/claude/`, this section), their `codex` (below) and a hosted service
  (below). `ai::program` is what the two programs share (time limit, Cancel, failures to start). Flags were checked against `claude --help`
  2.1.346 and code.claude.com/docs/en/headless; check again before adding one.
- Every call: `-p --output-format stream-json --verbose --include-partial-messages --json-schema <schema>
  --tools "" --permission-mode dontAsk --no-session-persistence --strict-mcp-config --disable-slash-commands
  --system-prompt <fixed line>`, plus `--safe-mode` unless the repo-folder opt-in (D4) is on. No tools means the
  model can only answer; the app does every write through the typed writes after the user accepts.
- Instructions and data go on stdin (`Runner::run_piped`, which logs `[stdin: N bytes]`, never the text).
- `--max-budget-usd` and the cost line only for API-key sign-ins (`SignIn::bills_by_key`, D6).
- Accounts are `CLAUDE_CONFIG_DIR` folders under the app data dir (`ai-accounts/claude/<n>`); the app never sets a
  key or token. Sign-in runs `claude` in a terminal (`ai::accounts::add`).

## Codex (`src/ai/codex/`)

- `codex exec --json ... -`, checked against codex-cli 0.180.0. The schema and instructions are files (`<data>/ai/codex/`),
  since it takes them no other way. OpenAI's strict schemas need every field required, so `model::schema` lets an optional
  one be null and `model::answer` drops the nulls: a task's `parse` sees what it always did.
- It prints no partial text, so the commit box shows "Writing a message…" and then the whole message.
- `-c` is marked deprecated in its help but is the only way to give some settings without writing in the user's folder.
- **To see what it really sends, without an account**: run a small HTTP server that answers `POST /v1/responses` with a
  stream of events (`response.created`, `response.output_item.done`, `response.completed`), and add to the app's own
  arguments `-c model_provider="t"` and `-c model_providers.t={name="t",base_url="http://127.0.0.1:<port>/v1",`
  `env_key="FAKEKEY",wire_api="responses",request_max_retries=0,stream_max_retries=0}` with a throwaway `CODEX_HOME`. Read
  `input` in the body: the tools are in an `additional_tools` item, not in `tools`. Answer with a `custom_tool_call` named
  `exec` to try them. The default model can be offered other tools than a named one: try both.
- `src/ai/codex/fixtures/` were printed that way by the real program.

## The hosted service (`src/ai/hosted/`)

`ai::Backend` is the program or the service; tasks only see `Provider`, so they need nothing extra. `hosted/mod.rs`
is the call (retries, cancel, timeout, log), `anthropic.rs` the format (pure: body, stream reader, errors, prices),
`key.rs` the store. Another service is a `ProviderKind`, a `Service` and a format module.

Checked against platform.claude.com/docs on 2026-12-22; check again before changing any of it:

- `anthropic-version: 2026-10-21`; effort is set explicitly and `thinking` left out. The models and prices are in
  `anthropic::SERVICE`. The free key check is `GET /v1/models?limit=1`.
- Structured output refuses `minimum`, `maxItems`, `maxLength` and the like, so `anthropic::schema` moves them into the
  description; each task's `parse` still enforces them. A new task's schema goes through the "every task" test.
- `"fallbacks": "default"` lets another model answer when the first declines. The answer is the **last** text block,
  and `usage.iterations` prices each attempt.
- A key for a whole organisation needs a workspace header; the app asks for a single-workspace key instead.

Tests: `hosted::use_server(url)` points the thread at `test_server`, and `key.rs` has a store of its own under test.

## What is sent

`ai::context::filter` is the only gate: ignored, binary, LFS pointer, secret path, secret line, oversize, then
the total cap (largest cut first). Every task gathers through `context::changes`/`staged`/`commit_changes`, so a
new task never reads files on its own. The preview (`Prepared`) names what goes and what is held back, and the
user sees it before the first send per repo.

## Adding a task

1. `src/ai/tasks/<name>.rs`: instructions, a JSON schema (add it to `tasks::SCHEMAS`), `gather`, and a pure
   `parse` with tests that refuses anything outside what was sent (a review finding on an unsent file, a rebase
   step for a commit not in the list).
2. A CLI command in `src/cli/groups/ai.rs` through `send`: it sends only with `--yes`; without it, exit 3 with
   the preview; `--dry-run` previews with exit 0 (D9). Add the `table.rs` row and regenerate the plugin
   reference (`cargo run --bin git-eze-cli -- skill render plugin/git-eze/skills/git-eze`).
3. The GUI entry, hidden while AI is off or `claude` is missing (D8; the palette also hides every `ai-`
   command then), words in `strings.rs`, the `icons::AI` picture. Inside a dialog or pane use the shared row,
   `ai_assist::Assist` + `Tab::assist_run(gather, parse, accept)`: it previews inline ("Send to Claude?",
   "Show full text") the first time or when a secret was held back, shows "Asking Claude…" with Cancel, and
   hands the answer to `accept`, which only fills fields; the dialog's own OK does the write. One-field
   dialogs use `field_dialog` (create branch, stash). A standalone answer uses `ai_run_and_show` (Copy).
   The commit box streams `Event::Text` into `AiDraft`, greyed until "Use this message".

**Commits split by AI** (`tasks/split_commits.rs`, `ui::tab::split_commits`, `cli::groups::ai_split`): the model is
sent numbered changes and answers with numbers, so it can only sort what is there. `offered` maps a number to the
changes it stands for (a file sent as its stat line is one number for all its hunks); a held-back file gets no
number and stays uncommitted unless the user moves it in. `parse` keeps a change in the first commit that names
it. The preview is shown every time, because the work sent is not only what the user staged. `Prepared.text` is the
numbered text, so "Show full text" shows what really goes. When making the commits stops early, the editor stays open over the changes as they are then (`git::split_commits::carry`), because a
message someone typed is not to be lost; for the same reason a commit emptied by moving stays, marked, and is not made.

Why the preview is inline in dialogs: a second dialog over the first would hide the fields the answer fills.
The commit box has no dialog, so it uses `ai_preview_dialog`.

## Tests

Automated tests never call a real model. `ai::fake::FakeClaude` records argv, env and stdin and replies with a
fixture from `src/ai/claude/fixtures/`. The maintainer authorized one trivial local subscription capture on
2026-12-16: `stream-subscription.jsonl` and refreshed subscription auth are scrubbed recordings; other streams
remain synthetic coverage. A new live capture still needs explicit authorization. Rebase-plan tests need the
full `cargo test` because they build the binary.

With `--json-schema` and `--tools ""`, 2.1.346 still advertises the internal `StructuredOutput` response tool.
It streams `input_json_delta` chunks, with no prose text deltas in the captured call. Read the final
`structured_output`; never require a text event for success. Safe mode preserves auth and permissions and can
still apply admin-managed policy/hooks (installed `--help`); it disables ordinary user/repository customizations.

## Seeing it in the running app without a model

Copy the script `FakeClaude::new` writes (`src/ai/fake.rs`) into a scratch folder as `claude.cmd` (or
`claude`), put `fixtures/auth-status-subscription.json` beside it as `status.out` and a stream such as
`stream-ok.jsonl` as `reply.out` (a `sleep` file holding `3` shows the progress state), and start the app with
that folder first on `PATH` and throwaway `GIT_EZE_*` folders. Checked this way on 2026-12-17: the commit
box's preview (binaries held back), "Writing a message..." with Cancel, the streamed draft, "Use this
message", and Settings' "Signed in to Claude as ...".

## Decisions and what is still owed

The maintainer's answers (D1-D10) are in `decisions/ai-assist.md`; the plan `ai-assist` closed with 0.1.3.
The synthetic streams (retry, budget, signed-out, no structured output) stay as they are: the maintainer chose
on 2026-12-17 to keep them with no further recorded call (`fixtures/README.md` says which are recorded).
