---
area: agent-process
---

# How the repo's agent conventions were set up

The repo's agent conventions were set up for a non-web Rust desktop app on 2026-12-14; what was swapped or left
out is listed at the end of `AGENTS.md`.

## Decisions

### D1. Should the repo get agent hooks that block risky commands, written without Bun?

status: open

**Evidence:** The standard's hooks (`guard.ts`, `stop-gate.ts`, `session-start.ts`) are Bun scripts that check npm,
`console.*` and a TypeScript typecheck. This repo has no Bun and no JavaScript (`Cargo.toml` is the only manifest),
so `.claude/settings.json` was added with auto memory off and no hooks. Today the git staging rules and the gates are
followed by hand.

- **A. No hooks for now (recommended).** Example: an agent that runs `git add -A` is not stopped by a hook; the rule
  in `AGENTS.md` and review catch it. Drawback: a rule broken by mistake is only seen at review.
- **B. Use Bun hooks, adapted for Rust.** Example: `git stash` is refused before it runs, and the turn
  cannot end with `cargo clippy` failing. Drawback: every machine working on the repo needs Bun installed, and the
  hooks need their own tests and upkeep.
- **C. A small Rust or shell hook for the git rules only.** Example: `git add -A` and `git reset --hard` are refused;
  nothing else changes. Drawback: a second tool to maintain, written by us, for one rule set.

**Recommendation:** A, because the repo has one writer most of the time and CI already holds the gates.

**Answer:**
