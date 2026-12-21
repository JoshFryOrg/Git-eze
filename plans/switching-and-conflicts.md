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
- Words: "switch to" rather than "check out" (`decisions/plain-words.md`).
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

## Progress (2026-12-18, branch `feat/switching-and-conflicts`)

- Phase 1 **done** (measured by reading the code paths, not timed on a large repository): a branch switch
  only refreshed after git answered, so the bold label and WIP row moved late, and the refresh's
  `merge_graph` re-selected HEAD (closing an open working-tree diff); a worktree switch set `status = None`
  (right panel "Loading", WIP row gone) until the new status was read. UI tests now pin the fixed
  behaviour (`a_branch_switch_shows_at_once_and_never_blanks`, `a_refused_branch_switch_is_put_back`).
- Phase 2 **done**: `RepoState::show_switch` / `undo_switch`, called by `checkout_local` and a remote
  checkout onto an existing local branch (a branch created from a remote has no label to move yet and
  appears with the refresh). Selection kept when the commit is still in the graph, else HEAD selected and
  scrolled into view (`ScrollStrategy::Nearest`; the list has no animated scroll).
- Phase 3 **done**: the old folder's status stays on screen, dimmed and click-blocked
  (`RepoState::status_stale`), until the new one is read; the sidebar already marked the current worktree
  bold. The open diff, rebase and conflict views still close on a worktree switch (they belong to the old
  folder).
- Phase 4 **done**: the Conflicted list was already above the changed files; the conflict editor now sits
  below the graph (30% kept, `layout::CONFLICT_GRAPH_SHARE`); Continue / Skip / Abort moved from the banner
  to `render_op_box` in the commit box's place; the banner keeps the summary and Resolve. While an
  operation is paused the working tree stays selected. Test: `a_merge_conflict_sits_in_the_right_panel_with_the_graph_kept`.
- Phase 5: open (screenshots and the usability script).

## Maintainer decisions

None yet.
