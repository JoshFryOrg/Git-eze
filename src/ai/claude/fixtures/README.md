# Claude CLI fixtures

`auth-status-subscription.json` and `stream-subscription.jsonl` were captured on 2026-12-16 with Claude Code
2.1.346, using the maintainer's explicitly authorized existing local subscription. Auth came from
`claude auth status --json`. Email, organization, local folders, expiry and protocol identifiers are scrubbed;
the init event retains only protocol facts (local configuration inventories are omitted). No credential values
were recorded and no repository content was sent. Only scrubbed output is retained.

The capture used exactly `args::call`'s default safe-mode argv and fixed `SYSTEM_PROMPT`, with this schema:

```json
{"type":"object","properties":{"answer":{"type":"string","enum":["ok"]}},"required":["answer"],"additionalProperties":false}
```

Stdin was `Return the JSON object {"answer":"ok"}. This is a trivial fixture capture; no files or tools are needed.`
The working directory was an empty temporary folder, `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`, default local
auth (no `CLAUDE_CONFIG_DIR` override), no model/effort/budget override. Exit 0, no stderr. The init tool list
contained only the internal `StructuredOutput` response tool despite `--tools ""`; JSON argument deltas are
`input_json_delta`, not `text_delta`. The final `result.structured_output` is the answer. The parser deliberately
ignores those argument deltas; callers must accept successful output even when there were no prose events.

The other streams and API-key auth are synthetic coverage of documented success/error/retry shapes, not claims
of captured provider behavior. Signed-out auth retains its earlier recording. Tests replay fixtures and never
call a provider.

**Derived from the recording (2026-12-16).** `stream-ok`, `stream-retry`, `stream-budget`, `stream-is-error` and
`stream-no-structured` were rewritten so every event they share with `stream-subscription.jsonl` has its exact
shape: the same field names, in the same order, with the same types (the `system/init` event, the `stream_event`
envelope with `parent_tool_use_id`, `uuid` and `api_message_id`, the `assistant` message with its `usage`, and
the `result` event's fields from `duration_api_ms` to `uuid`, a subset of the recorded result kept in its order),
with the scrubbed ids. Only the values each case needs differ: `stream-ok` keeps `text_delta` prose (the
commit-message path) and its `subject`/`body` answer; `stream-retry` keeps the documented `system/api_retry`
event (no retry happened in the recording, so that event's fields are from the headless docs, with the recorded
`session_id`/`uuid` placement); `stream-budget` is `error_max_budget_usd` (its `terminal_reason` value is a guess);
`stream-is-error` is a signed-out run reported as a `success` result with `is_error: true`, as the docs say;
`stream-no-structured` has prose and no `structured_output`. Why derived and not recorded: the agent that wrote
them may not spend the maintainer's subscription, and these cases (a rate limit, a budget stop, a signed-out
run) cannot be produced on demand. The maintainer chose on 2026-12-17 to keep them as they are,
with no further recorded call (`decisions/ai-assist.md`, D10; `plans/release-0.1.3.md`).

Flags checked against installed `claude --help` and the official
[headless docs](https://code.claude.com/docs/en/headless) and
[CLI reference](https://code.claude.com/docs/en/cli-reference).
