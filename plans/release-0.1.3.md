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
- **Code of conduct:** Contributor Covenant 2.1; reports go privately through GitHub (no email address).
- **Windows arm64:** build it (`aarch64-pc-windows-msvc` `.msi`). Code signing is not done now; how it would be
  done is recorded in `decisions/release-pipeline.md`.
- **Video:** aim for full playback, with no bundled decoder that needs licensing: use each OS's own media
  framework.
- **AI fixtures (ai-assist D10):** keep the built `stream-json` fixtures; no recorded call.

## Work

1. Speed plan P1-P5 (P6 only if P1 shows a cost P3/P4 can't fix).
2. README section, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, the template's AI question.
3. Windows arm64 asset.
4. Video playback through the OS.
5. Each old plan's leftovers and owed screenshots, then delete the plan.
