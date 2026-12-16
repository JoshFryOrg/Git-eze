# Claude CLI fixtures

`auth-status-*.json`: `claude auth status` output from Claude Code 2.1.346 (2026-12-16), the signed-in one
with its email and organisation replaced. `auth-status-api-key.json` is built from that shape with an API-key
method; replace it with a recording when one is available.

`stream-*.jsonl`: `claude -p --output-format stream-json --verbose --include-partial-messages` lines, built
from the documented shapes (code.claude.com/docs/en/headless: `stream_event` text deltas, `system/api_retry`,
the `result` message with `is_error`, `total_cost_usd` and `structured_output`). No model was called to make
them (the plan forbids spending tokens in tests and checks); the maintainer may replace them with recordings
of a trivial prompt, ids scrubbed.
