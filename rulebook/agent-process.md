# Agent process

Written by agents and can be wrong: the maintainer is the authority. A rule that blocks the work, contradicts the
code or gives no reason is asked about, and an upheld challenge is fixed here in the same change.

## Before work

- Read `AGENTS.md`, then the rulebook file and skill for every map row the change touches. Reason: most traps here
  fail silently (a lock taken behind the user's terminal, a parser that reads human output).
- Read the gitignored `PROJECT.md` at the main checkout's root for how work is tracked and shipped. No file means
  plans and pull requests.
- Work in flight is `plans/<name>.md` (state in `plans/README.md`); the app's own decisions are `decisions/git-eze.md`.

## The message board

- One untracked `agent-messageboard.md` at the main checkout's root. Add a line under `## Tasks In Progress` while
  working; log shared or heavy work (a long build, running the app against a shared repo) under `## Important
  info` before starting it. Edit only your own lines. Reason: parallel agents otherwise collide on one working tree.

## Git

- **Stage files by name.** Never `git add -A` / `git add .`, `commit -a`, `stash`, `reset --hard`, `checkout .`,
  `clean -f`. Read `git diff --staged` before every commit. Reason: you are not the only writer; those commands
  sweep up or destroy another agent's work.
- **Never run a whole-tree writer while another writer is active.** `cargo fmt` formats the whole crate: run it only
  when you are the only writer, otherwise `rustfmt` the files you changed.
- **Commit at every coherent step, on the current branch** (branch only when asked or when on `main`).
  Conventional messages (`feat:`, `fix:`, `chore:`, `docs:`, `test:`, `refactor:`, `ci:`) with a body saying what
  and why, ending with a `Co-Authored-By:` trailer naming the model.
- **Push only your own branches**, never `develop`, `uat` or `main` (pushing them starts CI and releases), and make
  no branch that tracks either. No force push unless the maintainer asks. Merging is the maintainer's.
- **Merge only when every check has passed** (maintainer, 2026-12-16): read `gh pr checks <n>` and see all green
  first. Never `gh pr merge --auto`: with auto-merge off for the repo it merges at once, before CI (a pull request
  once merged failing this way). A release tag goes only on a `main` commit whose CI passed. Reason: `develop` held failing
  code and the maintainer asked why we shipped.
- **Run every gate locally that CI runs** on the platforms this machine has (Windows MSVC natively, Linux through
  `docker build -f ci/Dockerfile .`); install a missing toolchain rather than skip its gate (maintainer,
  2026-12-16). macOS and aarch64 Linux are checked only by `deploy.yml`'s native runners.
- **One branch and one PR per release, not one per fix** (maintainer, 2026-12-16): work for the next release
  collects on `next/<version>`, gated locally (the CI image in Docker runs the same gate), and gets a single PR
  when it is ready. Reason: every PR runs CI, and a stream of small PRs
  overloaded the runner.
- **Clean up as you go**: delete a branch and its worktree once its work is in `develop` (2026-12-15).
- **One subagent at a time** while the maintainer is away; work on without stopping and gather every question
  for when they return, asked in one batch, in plain words (the maintainer does not write Rust) (2026-12-15).
- **Pull requests target `develop`**; `main` only receives releases from `develop` (maintainer's decision,
  2026-12-14). Fill every section of `.github/PULL_REQUEST_TEMPLATE.md` honestly. Branches are
  `phase/<n>-<name>`, one per plan phase, stacked: their PRs go into `develop` in order, `phase/1` first.
- Never commit `target/`, `PROJECT.md`, `.claude/settings.local.json`, secrets or user data.

## Naming other products

- **Never name another Git client product** in any file or commit message. Say "the reference client" for the
  product the maintainer compares against. Reason: the app is its own product and copies no product's look,
  branding or code (maintainer's direction, 2026-12-14; see `rulebook/project-and-stack.md` for the licence rule).

## Decisions and direction

- **Do what was asked, and keep the look of what it touches.** A redesign is offered, never shipped unasked.
- **Don't revert, swap or abandon a direction the maintainer chose**; report the finding.
- **Fix the root cause** with the deterministic signal, never a tuned timeout or retry. A workaround is proposed,
  not applied.
- **A fix that failed twice means stop guessing and search the web**: GPUI is pre-1.0 and drifts from training data.

## Asking the maintainer

- About work in flight: in that plan's `## Maintainer decisions`. Otherwise a `### D<n>` entry in
  `decisions/<feature>.md` from `decisions/TEMPLATE.md`. Then carry on with whatever does not depend on it.
- One format: the question in one plain sentence; `**Evidence:**` with a source; two to four options, each with
  `Example:` and `Drawback:`; `**Recommendation:**`; an empty `**Answer:**`. No jargon.
- Record a decision only when a later agent could plausibly re-derive or undo it.

## No agent memory store

- Auto memory is off in `.claude/settings.json`. What was learned goes into a home (`rulebook/`, a skill,
  `GLOSSARY.md`, `decisions/`, the plan) in the change that taught it.

## Verified means

- The three gates are green AND a UI change has been seen running (screenshots of the real window). Say what was
  run and what was not. A run over 30 minutes is asked for first.
