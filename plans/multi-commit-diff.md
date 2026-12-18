# Plan: see the changes across several commits

Status: phases 1 and 2 built (branch `feat/multi-commit-diff`); phase 3 (Shift+Up/Down, Escape, manual-checks) open. Asked for by the maintainer, 2026-12-18.

## Goal

Pick several commits in the graph and see what they change together, in the right panel, without leaving the graph:

- **Ctrl+click** (Cmd on macOS) a second commit: the panel says "Viewing diff between 2 commits" and lists
  every file the two commits and those between them changed (D2).
- **Shift+click**: every commit in the run from the selected one is picked; the panel says "Viewing diff of 5
  commits" and lists the files the run changed, as one change.
- Clicking a file opens its diff in the centre, as for one commit today.
- A plain click goes back to one commit.

The right panel is the point (maintainer, 2026-12-18: "the clarity on the right is very useful for making it
clear what you're doing"): it always says how many commits are picked and what is being compared, and lists
them, so the user never guesses what the file list stands for.

## What is already there

- `Tab::mark` (`src/ui/tab.rs`) already keeps Ctrl and Shift picks in `Tab::marked`, for cherry-pick and squash of
  several. Picked rows are already tinted.
- `git::diff::PatchSource::Between { from, to, file }` and `Range { base, head, file }` already read a file's diff
  between two revisions (`src/git/diff.rs`), and `git/compare.rs` lists the files between two revisions.
- The right panel (`render_detail`) shows one commit: its message, author and changed files.

So the work is mostly the right panel and one typed read.

## Phases

### Phase 1: a typed read for the files across picked commits (`src/git/`)

- `Repo::files_across(from, to) -> Vec<FileChange>`: `git diff --name-status -z -M <from> <to>`, parsed by the
  existing name-status parser, `Mode::Background`.
- Which `from` and `to`, in a pure function with tests in `app/`, `picked_span(picked, commits) -> (from, to)`:
  - Any picks, Ctrl or Shift, two or more, gaps or not: from the oldest's parent to the newest (D1, D2).
  - The oldest is the root commit: use git's empty tree as `from`.
- Fixture tests on a `testutil` repo: two commits, a run of three, a run including the root, a merge in the run.
- The CLI gets the same call: `git-eze-cli diff --between <a> <b>`, per "one implementation, two front ends".

### Phase 2: the right panel for several commits (`src/ui/tab.rs`, `ui/strings.rs`)

- When `marked.len() > 1`, `render_detail` shows instead of one commit:
  - a heading "N commits selected";
  - "Viewing diff between 2 commits" or "Viewing diff of N commits";
  - a card per picked commit (avatar, summary, date, author, short id), newest first; clicking a card selects just
    that commit;
  - "N modified" and the file list, with the same Path / Tree switch as one commit's list.
- The file list is read in `cx.spawn` when the picks change (and dropped if they change again first); a spinner
  shows until it arrives (`pattern::loading`).
- Clicking a file opens `PatchSource::Between { from, to, file }` in the centre.
- Words in `ui/strings.rs`; colours from the theme; both themes.

### Phase 3: polish and proof

- Keyboard: Shift+Up / Shift+Down grow the run from the selected row; Escape clears the picks.
- The existing cherry-pick and squash items in the right-click menu keep working on the same picks.
- Screenshots: two commits picked with Ctrl, a run of five with Shift, a file's diff opened from each, in dark and
  light.
- `docs/manual-checks.md` gets the Ctrl and Shift steps; the glossary gets "picked commits" if a new word is used.

## Maintainer decisions

### D1. When the Ctrl-picked commits have gaps between them, what should the list show?

status: answered

**Evidence:** Ctrl can pick commits 1, 3 and 5 with 2 and 4 left out (`Tab::mark`). Git can show one combined
change from the oldest to the newest, but that includes 2 and 4.

- **A. Everything from the oldest to the newest (recommended).** Example: picking 1, 3 and 5 lists what 1 to 5
  changed, the same as a Shift run. Drawback: it includes the changes of the commits left out.
- **B. Only the picked commits' own changes, added up.** Example: picking 1, 3 and 5 lists the files each of
  them touched; a file shows the three changes one after another. Drawback: more work, and it is not a single
  diff git can produce.

**Recommendation:** A, because it is what git and the reference client show, and it is one clear diff.

**Answer:** A, oldest to newest (maintainer, 2026-12-18).

### D2. Should two Ctrl-picked commits compare the two snapshots, or include both commits' own changes?

status: answered

**Evidence:** The reference client's first picture says "Viewing diff between 2 commits".

- **A. The difference between the two snapshots (recommended).** Example: picking B then D shows how D's files
  differ from B's, so B's own changes are not included. Drawback: it differs from a Shift run of B to D, which
  includes B's changes.
- **B. The same as a run.** Example: picking B and D shows B, C and D's changes together. Drawback: the two
  clicks then mean the same thing, so "between" is lost.

**Recommendation:** A, because "between two commits" reads as comparing two points.

**Answer:** B, the same as a run (maintainer, 2026-12-18).
