---
area: agent-process
---

# How the repo's agent conventions were set up

The repo's agent conventions were set up for a non-web Rust desktop app on 2026-12-14; what was swapped or left
out is listed at the end of `AGENTS.md`.

## Decisions

### D1. Should the repo get agent hooks that block risky commands, written without Bun?

status: applied

**Answer:** No (2026-12-14). No hooks; `.claude/settings.json` only turns auto memory off, and the git and gate
rules in `AGENTS.md` are followed by hand and checked at review and in CI.
