---
area: git-integration
---

# Saved flows

A flow is a named list of steps run with one press, such as a release. The question was asked in the 0.1.6 plan,
which is deleted when 0.1.6 ships. Code: `src/app/flows/`, `src/ui/tab/flows.rs`, `src/cli/groups/flow.rs`. Rules:
`rulebook/git-integration.md`, "Saved flows".

## Decisions

### D1. Should a saved flow be able to run commands someone typed?

status: applied

**Evidence:** a flow shared in the repository is a file others can change, and a typed command in it would run on
this machine; `AGENTS.md` says commands are never shell text.

- **A. Git steps only (recommended).** Example: fetch, merge, push and tag, with no `npm test`. Drawback: tests and
  deploys are run by hand.
- **B. Commands too, approved on each machine.** Example: `npm test` runs after "Allow", and asks again when it
  changes. Drawback: a careless click runs someone else's code.
- **C. Commands only in flows you made yourself.** Example: your own "Release" can run `npm test`, but flows that
  came with a repo can only do git steps. Drawback: teammates can't share the test step.

**Recommendation:** A, because it covers a release safely and commands can be added later.

**Answer:** C (maintainer, 2026-12-22: "D1. C").

**Where it landed** (how the build reads the answer; an agent's reading, not the maintainer's words):

- Your own flows are `flows.toml` in the app's config folder. Only they may hold a command step.
- `.git-eze/flows.toml` in a repository holds git steps only. One with a command step, or anything not known, is
  refused whole with the reason (`flows::file`).
- Sharing leaves command steps out and names them before writing. A repository's flow has none to copy.
- A command step is one program and its arguments, found on `PATH` once, shown in full and run through `Runner`.
- The preview shows every step filled in. What runs is that plan: the file, values and repository are read again
  first, and any difference stops it (`flows::run::start`).
- **Starting a CI run is also for your own flows only** (an agent's choice, to confirm): it does something outside
  git, on a server, so a file a stranger can change should not do it.
