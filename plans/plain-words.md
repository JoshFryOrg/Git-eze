# Plan: plain words everywhere (0.1.5)

Status: in progress on `next/0.1.4` (folded into 0.1.4 by the maintainer, 2026-12-18). Asked for by the maintainer, 2026-12-18.

## Goal

Someone new to git can use every screen without knowing git's own words. "Checkout", "HEAD", "detached",
"upstream", "rebase", "stash", "fast-forward", "ref" and the like are the machinery; the screen says what
happens to the user's work instead. Git's word may stay beside the plain one where people search for it (in
a tooltip or the command log), never as the only explanation.

The prompt that started it (the "Check out a commit?" dialog, from double-clicking a commit's label):

> **Check out a commit?** HEAD will be detached at this commit; new commits will not be on any branch until
> you create one. Commit: 80d5ab44 · [Cancel] [Checkout]

What it should say instead, for example:

> **Look at the project as it was at "feat(welcome): remove a folder from Recent"?** Your files will change
> to match that commit. You can look around and build, but anything you commit here won't be saved to a
> branch unless you make one. · [Cancel] [Go there] (More options: Start a branch here)

## Where it applies

`src/ui/strings.rs` has about 95 user-visible strings with git words in them (`HEAD`, `detached`,
`checkout`, `upstream`, `rebase`, `stash`, `fast-forward`, `index`, `ref`). Examples:

| Now | Problem |
| --- | --- |
| `DETACHED` "detached HEAD" | Two git words, no meaning. |
| `CHECKOUT_DETACHED` "Checkout this commit (detached)" | Says how, not what happens to the files. |
| `DETACH_DESC` (above) | |
| `PULL_DIVERGED` "...its upstream have both moved on, so it cannot fast-forward. Pull with Rebase or Fast-forward if possible..." | Three git words and two menu names in one sentence. |
| `SET_UPSTREAM*` "Set upstream" | Means "choose where this branch pushes and pulls". |
| `WT_DETACHED` "detached" | A worktree that is on a commit, not a branch. |
| `SLOW_GRAPH` / `SETH_AUTO_CG` "history index" | Fine, but check against the rest. |

## Phases

1. (done 2026-12-18) **Inventory and word list.** List every string in `strings.rs` that uses a git word. Agree one plain word
   for each idea in `GLOSSARY.md` (the "UI word" column), for example "switch to" for checkout, "not on a
   branch" for detached HEAD, "where it syncs" for upstream, "set aside" for stash (keeping "Stash" as the
   button label if the maintainer prefers; D1).
2. (done 2026-12-18) **Dialogs and errors first.** Every confirmation says what will happen to the user's files and branches,
   in one or two sentences, with the risky part last, and names the commit by its message, not its id.
   Errors from `git::problem::classify` get the same treatment.
3. (done 2026-12-18) **Menus, buttons and tooltips.** Then the rest of `strings.rs`, with `ui::scan` gaining a check that a
   new string with a listed git word also has a plain explanation (a tooltip or a glossary row).
4. **Check with a new person** (for the maintainer, still to do). Run `docs/usability-script.md` with someone who has not used git; note every
   word they stopped at.

## Maintainer decisions

### D1. Should well-known git words stay as button labels, with the plain meaning in the tooltip?

status: answered

**Evidence:** The toolbar says Stash, Pop, Fetch, Pull, Push (`src/ui/strings.rs`); people who already
know git look for these words, and other git tools use them.

- **A. Keep the five toolbar words, explain everything else in plain words (recommended).** Example:
  "Stash" stays on the button, its tooltip says "Set your changes aside to work on something else"; the
  detached-HEAD dialog is rewritten. Drawback: a new user still meets five git words.
- **B. Plain words everywhere, git's word only in the tooltip.** Example: "Set aside" on the button, tooltip
  "git stash". Drawback: people who know git have to learn new labels.

**Recommendation:** A, because those five are also what tutorials teach, and the confusing ones are the
dialogs and states.

**Answer:** A (agent's choice, 2026-12-18: the maintainer asked for this work to be finished while away, so the recommendation is built; to confirm).
