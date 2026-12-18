# Plan: fluid switching between branches and worktrees, and conflicts in the right panel (0.1.5)

Status: in progress on `next/0.1.4` (folded into 0.1.4 by the maintainer, 2026-12-18). Asked for by the maintainer, 2026-12-18.

## Goal

1. **Switching feels instant and continuous**, like the reference client: double-clicking a branch label
   switches to it; double-clicking a worktree (its label on the graph or its sidebar row) shows that worktree
   in the same tab, its work in progress included. The graph, sidebar and right panel stay on screen and
   change in place; nothing blanks, jumps or reloads from the top.
2. **Merge conflicts sit in the right panel**, in the same flow as making a commit: the conflicted files
   listed where the changed files are, each opening its resolution in the centre, and Continue / Abort where
   the commit button is. Today `ConflictEditor` replaces the graph (`ui/tab/conflicts.rs`).

## What to look at

- `Tab::opened` already keeps a sibling worktree's commits and branches on screen when switching between
  worktrees of one repository (`lifecycle.rs`, "Another worktree of the repository already open here");
  check every step of a switch for anything that clears state first (`status = None`, selection reset,
  the right panel's loading state, the graph's scroll position, the open diff).
- A branch switch (`checkout_local`, `follow_held_branch`, `checkout_remote`) runs `run_write` and then a
  refresh: measure the time from the double-click to the new HEAD showing, and show the switch at once
  (the new branch bold, the WIP row moved) while git runs, rolled back with the error if it fails.
- Words: "switch to" rather than "check out" (`plans/plain-words.md`).
- Keep the scroll position and the selected row across a switch when the commit is still in the graph;
  otherwise select the new HEAD and scroll it into view smoothly.

## Phases

1. Measure: record each step of a branch switch and a worktree switch on a large repository (frames with
   empty or loading panels, time to settle). Screenshot every frame that blanks.
2. Branch switch: optimistic HEAD move, no blank panels, selection and scroll kept.
3. Worktree switch: same tab, kept graph, the WIP row and right panel for the new folder as soon as its
   status is read; sidebar marks the current worktree.
4. Conflicts in the right panel: a CONFLICTS list above the changed files during a merge, rebase or
   cherry-pick; a click opens the file's choice cards and editor in the centre (as the diff opens today);
   Continue / Skip / Abort in the commit box's place; the graph stays visible.
5. Proof: screenshots of each step at desktop and narrow widths, both themes; the usability script run.

## Maintainer decisions

None yet.
