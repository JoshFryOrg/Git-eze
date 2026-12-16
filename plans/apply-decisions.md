# Apply the nine maintainer decisions

Status: building on `phase/28-decisions`, based on `aad609c`.

The maintainer asked to implement all nine changes on 2026-12-16. Answers are recorded in commit
`850984d` on `plan/forges-and-next`; this plan tracks their implementation together.

## Goals and phases

| Phase | Observable result | State | Proof |
| --- | --- | --- | --- |
| 1 | A successful GitHub push with git credentials offers Sign in / Not now once per repo | pending | pure policy and UI flow |
| 2 | Windows installer offers Add CLI to PATH, checked by default | pending | installer build and table inspection |
| 3 | Claude parser fixtures come from one tiny real local subscription call | pending | scrubbed fixture parser tests |
| 4 | GitLab hides Request changes through a capability | pending | capability tests and UI |
| 5 | Gitea accepts PR descriptions, comments and review text through tea argv | pending | fake tea, exact argv, written text-only exception |
| 6 | Bitbucket uses git's saved credentials per repository username, never persists or logs credentials | pending | mock HTTPS transport and fake git credential helper |
| 7 | Dropping a onto b offers checkout b and merge a, rebase a onto b, Cancel | pending | pure choices and temporary-repo operation tests |
| 8 | Stack parents are read and written through git config | pending | temporary-repo persistence, legacy settings migration |
| 9 | Workspace means a named set of repositories; tab view has a distinct simple name | pending | symbol sweep and full compilation |

## Implementation and scope

Keep the current look. Typed operations are shared by UI and CLI. Background git/network work never runs
on the UI thread. Bitbucket alone gains authenticated HTTPS using a short-lived credential obtained from
the user's git helper; no credential reaches logs or disk. The tea exception covers user text, never tokens.
Stack parents use `git config --local branch.<name>.stackParent`; existing app-saved stacks migrate without
silently losing a user's chain. Existing window/session wire formats stay compatible during the view rename.

The planner calls for isolated phase children. They implement Bitbucket, packaging/Claude evidence, and
stack persistence. The parent owns UI policy, drag/drop, tea text, naming, integration and final gates.
Children hand back commits and exact proofs owed; only the parent runs the combined full gates.

## Maintainer decisions

All nine feature choices are answered.

### D1. May this run continue beyond 30 minutes to finish and verify all nine changes?

status: applied

**Evidence:** The combined `cargo clippy --all-targets` build is compiling GPUI dependencies;
the repo guide requires asking before a run exceeds 30 minutes.

- **A. Finish all nine (recommended).** Example: integrate, gate and attempt desktop checks.
  Drawback: allow roughly 30-45 more minutes.
- **B. Stop at the time limit.** Example: commit completed work and record remaining steps.
  Drawback: features or checks remain unfinished.

**Recommendation:** A, to complete the requested implementation.

**Answer:** A. Finish all nine (maintainer, 2026-12-16). Continue to completion and verification.

## Verification and handover

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. Run the desktop app with
throwaway GIT_EZE_CONFIG_DIR, GIT_EZE_CACHE_DIR and GIT_EZE_DATA_DIR, inspect changed flows in the real
window. Check installer tables/build; never install into real user data for a test. Never call a real forge
in tests. Only the specifically authorized trivial Claude call may use the user's subscription.

## Proofs owed

Will be updated with actual commands, outcomes and any host checks that cannot run here.
