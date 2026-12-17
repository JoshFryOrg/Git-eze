---
name: git-eze-ai
description: Use in Git-eze before changing AI assistance (src/ai/, the AI commands in src/cli/groups/ai.rs, src/ui/tab/ai.rs): adding a task, changing what is sent, the claude CLI flags, sign-in folders, or tests that need a provider.
---

last-verified: 2026-12-17

# AI assistance: the reasoning

Rules live in `rulebook/network-and-privacy.md` ("AI assistance through provider programs") and
`rulebook/git-integration.md`; this is the why and the workflow.

## How a call is made

- One provider today: the user's `claude` CLI (`src/ai/claude/`). Flags were checked against `claude --help`
  2.1.346 and code.claude.com/docs/en/headless; check again before adding one.
- Every call: `-p --output-format stream-json --verbose --include-partial-messages --json-schema <schema>
  --tools "" --permission-mode dontAsk --no-session-persistence --strict-mcp-config --disable-slash-commands
  --system-prompt <fixed line>`, plus `--safe-mode` unless the repo-folder opt-in (D4) is on. No tools means the
  model can only answer; the app does every write through the typed writes after the user accepts.
- Instructions and data go on stdin (`Runner::run_piped`, which logs `[stdin: N bytes]`, never the text).
- `--max-budget-usd` and the cost line only for API-key sign-ins (`SignIn::bills_by_key`, D6).
- Accounts are `CLAUDE_CONFIG_DIR` folders under the app data dir (`ai-accounts/claude/<n>`); the app never sets a
  key or token. Sign-in runs `claude` in a terminal (`ai::accounts::add`).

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
Still owed, and only on the maintainer's own `claude` (an agent may not spend the subscription): real
recordings of a rate-limit retry, a budget stop, a signed-out run and a reply with no structured output, to
replace the synthetic fixtures (`fixtures/README.md` says which). A second provider (A9) is designed in
`rulebook/network-and-privacy.md` only.
