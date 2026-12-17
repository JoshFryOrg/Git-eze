---
area: git-integration
---

# Next features: safety, everyday ease, teams

The maintainer's answers from the next-features plan (N1 to N3), kept when the plan was deleted on 2026-12-16 with everything built (in the history). Rules: `rulebook/git-integration.md`, `rulebook/forges.md`, `rulebook/ui.md`.

## Decisions


### D1. May the app write its own backup refs before destructive actions?

status: applied

**Evidence:** The rule says git's pointers change only through the user's `git` (`AGENTS.md`). josh may already
keep private refs under `refs/josh/` (maintainer's decision, 2026-12-14). A backup ref would be written by the
user's git (`git update-ref`), but on the app's initiative.

- **A. Yes, under `refs/git-eze/backup/`, hidden and clearable (recommended).** Example: you reset `main` by mistake;
  the undo timeline shows "Before reset, 10:41" and puts it back even after the reflog expires. Drawback: extra refs
  in the repo (they never push, because they sit outside `refs/heads` and `refs/tags`).
- **B. No: rely on the reflog only.** Example: the same undo works until `gc` expires the reflog entry (90 days by
  default; 30 for unreachable commits). Drawback: dropped stashes and some unreachable commits can be lost sooner.

**Recommendation:** A, because "nothing the user does is lost" should not depend on gc timing.

**Answer:** A, hidden under `refs/git-eze/backup/` (maintainer, 2026-12-15).

### D2. How long are backup refs kept?

status: applied

**Evidence:** git keeps unreachable reflog entries 30 days by default (`gc.reflogExpireUnreachable`).

- **A. 30 days, then removed on the next app start (recommended).** Example: last month's backups disappear by
  themselves. Drawback: an old mistake found later can't be undone from them.
- **B. Until the user clears them.** Example: nothing goes away unless asked. Drawback: they build up over time.

**Recommendation:** A, because it matches git's own default for unreachable work.

**Answer:** A, 30 days (maintainer, 2026-12-15, given with D1).

### D3. How often may notifications check the provider in the background?

status: applied

**Evidence:** Each check is a provider CLI call (`gh api`), counted against the account's rate limit (5,000 an
hour for GitHub with a token).

- **A. Every 5 minutes while the app is open, and on window focus (recommended).** Example: a review request shows
  within a few minutes. Drawback: a few hundred calls a day per account.
- **B. Only on window focus and on manual refresh.** Example: you see it when you come back to the app. Drawback:
  slower to notice.

**Recommendation:** A, because it is fast enough to be useful and well inside the limits.

**Answer:** A, every 5 minutes and on focus (maintainer, 2026-12-15).

### D4. Should a backup ref's name also say what it saved?

status: applied

**Evidence:** N1c's plan names a backup `refs/git-eze/backup/<time>-<action>`. Putting one back needs to know
whether it held a branch (which one), a stash or a remote branch's last fetched tip; git keeps no reflog for refs
outside `refs/heads` by default (`core.logAllRefUpdates`), so the name is the only place to keep it
(`src/git/backup.rs`).

- **A. Add the saved thing as a last part (recommended, built).** Example:
  `refs/git-eze/backup/1765880000-delete-branch/feature/login`; "Put it back" makes `feature/login` again.
  Drawback: the name is longer than the plan's.
- **B. Keep the plan's name and always put back as a new branch.** Example: every backup returns as
  `backup-1765880000`. Drawback: the user has to rename it, and a dropped stash comes back as a branch.

**Recommendation:** A, because "Put it back" can then return each thing as what it was.

**Answer:** A (maintainer, 2026-12-16).

### D5. What should dropping one branch onto another do when neither is checked out?

status: applied

**Evidence:** N2b's menu offers merge, rebase or cherry-pick only when the dragged or the target branch is the
checked-out one (`src/app/drop.rs`, `choices`); dropping `a` onto `b` while on `main` shows "Nothing to do there".

- **A. Only act on the checked-out branch (recommended, built).** Example: drag `main` onto `feature` to rebase
  it; drag `feature` onto `main` to merge. Drawback: rebasing `a` onto `b` from `main` needs a checkout first.
- **B. Also offer "Rebase a onto b", checking `a` out.** Example: the drop runs `git rebase b a`, leaving `a`
  checked out. Drawback: a drop silently changes which branch is checked out.

**Recommendation:** A, because a drop should never move the user to another branch unasked.

**Answer:** "If we're aiming it to be a merge, then offer the option of switch checkout and merge, rebase, or cancel" (maintainer, 2026-12-16): dropping a onto b with neither checked out offers "Check out b and merge a", "Rebase a onto b" (checks out a) and Cancel.

### D6. Where should a stack of branches be remembered?

status: applied

**Evidence:** N2a needs the list of branches in a stack between runs. git has no such idea; `git rebase
--update-refs` works from the top branch alone (`src/git/stack.rs`).

- **A. In the app's settings, per repository (recommended, built).** Example: `RepoPrefs::stacks` in the
  settings file; the command line reads the same file. Drawback: another clone or another tool does not see it.
- **B. In git's config (`branch.<name>.stackParent`).** Example: each branch names the one below it. Drawback:
  the app would write git's config, which the non-negotiables keep to the user's git.

**Recommendation:** A, because it keeps git's config untouched.

**Answer:** B, git config (`branch.<name>.stackParent`, written by the user's git) (maintainer, 2026-12-16), after the downsides were explained. Needs the non-negotiable on git config amended for this key.

### D7. What should the code call a workspace (a named set of repositories)?

status: applied

**Evidence:** "workspace" already names `ui::workspace::Workspace`, the tab's view, in the code and `GLOSSARY.md`.
N3e needs a code word for the plan's "workspace" (`src/app/repo_sets.rs`).

- **A. UI says "workspace", code says "repo set" (recommended, built).** Example: Settings holds `[workspaces]`,
  read into `Settings::repo_sets`; the palette says "Workspaces…". Drawback: two words for one idea, held together by
  the glossary row.
- **B. Rename the tab's view (`Workspace` to `RepoTab`) and use "workspace" everywhere.** Example: `app::workspaces`.
  Drawback: a wide rename across `src/ui` for no change a user sees.

**Recommendation:** A, because it changes nothing a user sees and nothing that already works.

**Answer:** "Keep it simple by renaming things so we're not clashing names. But keep names simple" (maintainer, 2026-12-16): rename the tab's view so "workspace" means one thing everywhere; short names, glossary updated.

### D8. Where should notifications come from?

status: applied

**Evidence:** GitHub has a notifications inbox (`gh api notifications`); GitLab, Azure DevOps and Gitea each have
something different or nothing their CLI prints as machine output. The app already reads the open change requests
every 90 seconds while focused (`src/app/github_state.rs`).

- **A. Compare two reads of the open change requests (recommended, built).** Example: a review asked of you shows
  in the bell at the next read; the same code works for every provider. Drawback: only the three kinds in the plan;
  a mention in a comment does not show.
- **B. The provider's own inbox where it has one.** Example: GitHub's mentions and comments show too. Drawback: one
  reader per provider, more calls, and the inbox's read marks are shared with the website.

**Recommendation:** A, because it costs no extra calls and works the same everywhere.

**Answer:** A (maintainer, 2026-12-16).

### D9. Which providers take comments on lines from the app?

status: applied

**Evidence:** GitHub's comments on lines go through `gh api repos/{repo}/pulls/{n}/comments`; glab, az and tea
have no line-comment command with machine output, so each would need its own REST call through `glab api`,
`az devops invoke` or none (`src/forge/mod.rs`, `inline_comments`).

- **A. GitHub now, the others when wired (recommended, built).** Example: on GitLab the "Comments on lines" section
  and Alt+C are hidden. Drawback: GitLab users review lines on the website for now.
- **B. Wire GitLab through `glab api` in this phase too.** Example: Alt+C works on a merge request. Drawback: more
  untested REST shapes now.

**Recommendation:** A, because each provider's shape needs its own fixtures before it is offered.

**Answer:** A (maintainer, 2026-12-16). The others were then wired on `next/0.1.2` (2026-12-16), each with its own
fixtures as the recommendation asked: GitLab, Azure DevOps and Gitea (`rulebook/forges.md`, "Review in the app").

### D10. Where does "Set up commit signing" write its settings by default?

status: applied

**Evidence:** `git config --local` changes one repository; `--global` changes every repository of the user
(`src/git/signing.rs`, `setup_commands`).

- **A. This repository, with a tick for all repositories (recommended, built).** Example: signing is on in this
  clone only unless "For all my repositories" is ticked. Drawback: a second repository needs the same steps.
- **B. All repositories by default.** Example: one setup signs everywhere. Drawback: the app changes the user's
  global git config with one click.

**Recommendation:** A, because a change outside the open repository should be asked for, not assumed.

**Answer:** A (maintainer, 2026-12-16).
