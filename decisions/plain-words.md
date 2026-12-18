---
area: ui
---

# Plain words everywhere

Someone new to git can use every screen. The word list is `GLOSSARY.md`, "Plain words"; the rule is
`rulebook/ui.md`, "Plain words"; the work was `plans/plain-words.md`.

## Decisions

### D1. Should well-known git words stay as button labels, with the plain meaning in the tooltip?

status: answered

**Evidence:** The toolbar says Stash, Pop, Fetch, Pull, Push (`src/ui/strings.rs`); people who already know git look
for these words, and tutorials teach them.

- **A. Keep the five toolbar words, explain everything else in plain words (recommended).** Example: "Stash" stays
  on the button, its tooltip says "Stash: set your changes aside to work on something else"; the detached-HEAD
  dialog is rewritten. Drawback: a new user still meets five git words.
- **B. Plain words everywhere, git's word only in the tooltip.** Example: "Set aside" on the button, tooltip
  "git stash". Drawback: people who know git have to learn new labels.

**Recommendation:** A, because those five are also what tutorials teach, and the confusing ones are the dialogs and
states.

**Answer:** A (agent's choice, 2026-12-18, to confirm: the maintainer asked for the work to be finished while away,
so the recommendation was built). Landed: the five buttons keep their labels and gain `FETCH_TIP`, `PULL_TIP`,
`PUSH_TIP`, `STASH_TIP`, `POP_TIP`; the scan test lets a capitalised "Stash" stand as the button's name.
