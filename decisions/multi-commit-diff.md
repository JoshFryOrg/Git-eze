# Diff across several picked commits: decisions

From `plans/multi-commit-diff.md`, built and shipped in 0.1.4 (2026-12-18). Lasting rules are in
`rulebook/ui.md` and the UI skill; the plan itself is in the history.


### D1. When the Ctrl-picked commits have gaps between them, what should the list show?

status: applied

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

status: applied

**Evidence:** The reference client's first picture says "Viewing diff between 2 commits".

- **A. The difference between the two snapshots (recommended).** Example: picking B then D shows how D's files
  differ from B's, so B's own changes are not included. Drawback: it differs from a Shift run of B to D, which
  includes B's changes.
- **B. The same as a run.** Example: picking B and D shows B, C and D's changes together. Drawback: the two
  clicks then mean the same thing, so "between" is lost.

**Recommendation:** A, because "between two commits" reads as comparing two points.

**Answer:** B, the same as a run (maintainer, 2026-12-18).
