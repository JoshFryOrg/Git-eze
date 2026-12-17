# Release 0.1.3: close every open plan

status: in progress (2026-12-17) on `next/0.1.3`.
branch: `next/0.1.3`, one pull request into `develop`.
supersedes: nothing. Closes `plans/ai-assist.md`, `plans/file-preview.md`, `plans/simple-by-default.md`,
`plans/git-eze.md` and `plans/performance.md`; this plan is deleted last.

## Why (the maintainer's direction)

> "For 0.1.3, we should be aiming to close and delete all open plans. We also need to add to the readme explaining
> that this has been solely AI developed, and also think about what we should write for contributors."

## Maintainer decisions (2026-12-17, asked in the session)

- **Closing plans:** build every leftover each plan lists, run the app and screenshot each owed check, move what
  lasts into `rulebook/`, skills and `decisions/`, then delete the plan.
- **Speed:** `plans/performance.md` D1-D3 all A.
- **README:** a full section on how the app is built solely by AI agents (the workflow, the rulebook, skills,
  decisions, how releases are checked).
- **Contributors:** any pull request is welcome, from people or AI. `CONTRIBUTING.md` points at `AGENTS.md`, the
  rulebook and the gates. The pull request template asks whether and which AI tools wrote the change. No DCO.
- **Code of conduct:** none (maintainer, 2026-12-17, after first choosing one).
- **Windows arm64:** build it (`aarch64-pc-windows-msvc` `.msi`). Code signing is not done now; how it would be
  done is recorded in `decisions/release-pipeline.md`.
- **Video:** aim for full playback, with no bundled decoder that needs licensing: use each OS's own media
  framework.
- **AI fixtures (ai-assist D10):** keep the built `stream-json` fixtures; no recorded call.

## Work

1. Speed plan P1-P5 (P6 only if P1 shows a cost P3/P4 can't fix).
2. README section, `CONTRIBUTING.md`, the template's AI question.
3. Windows arm64 asset.
4. Video playback through the OS.
5. Each old plan's leftovers and owed screenshots, then delete the plan.
6. Async everywhere (`plans/async.md`, maintainer: "Everything in 0.1.3").
7. **Rebase like the reference client** (maintainer, 2026-12-17: "We should be able to rebase and resolve merge
   conflicts within a rebase"). Checked on 2026-12-17 on a throwaway repo: an interactive rebase that stops twice
   on conflicts is resolved and continued in the app to the end (cards say "the branch you are rebasing onto" /
   "your commit ..."; Continue, Skip this commit, Abort). Left to build, after the async merge (it touches
   `src/git/history.rs`). **Built (2026-12-17):** all three below, tested against real git; screenshots owed (the
   screen was locked):
   - The banner says where the rebase is: "Rebasing topic: commit 2 of 3, 'Add line 3'" (from the
     `rebase-merge` folder's `msgnum`, `end`, `head-name` and `stopped-sha`, read through
     `git rev-parse --git-path`).
   - A HEAD label on the commit a detached HEAD points at, so the rebuilt commits are visible as they land.
   - A range with merge commits (maintainer, 2026-12-17: "Offer a choice"): instead of refusing, ask once per
     rebase, "Keep the merges" (`--rebase-merges`; merges shown as fixed rows that don't move) or "Flatten them
     into a straight line" (git's default). A stop on a merge resolves like any conflict. Built as: Keep runs
     `--rebase-merges` with no list (reordering around fixed merge rows needs git's label/reset/merge todo lines,
     a later step); Flatten opens the list with the merges left out.
