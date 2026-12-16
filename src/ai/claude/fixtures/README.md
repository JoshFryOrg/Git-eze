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
of captured provider behavior. Signed-out auth retains its earlier recording. `stream-ok.jsonl` stays synthetic
to exercise text deltas and the commit-message task shape. Tests replay fixtures and never call a provider.

Flags checked against installed `claude --help` and the official
[headless docs](https://code.claude.com/docs/en/headless) and
[CLI reference](https://code.claude.com/docs/en/cli-reference).
