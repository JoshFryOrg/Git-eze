# Next features: making git easy and safe

status: in progress (N1, N2 and N3 built; see each track's Landed note). These come after the plans in flight (`plans/git-eze.md`,
`plans/forges.md`, `plans/cli-and-plugin.md`, `plans/ai-assist.md`). Open decisions are below.
branch: `plan/forges-and-next` holds this plan. Building it means one branch per phase, `phase/17<letter>-<name>`.

## Why (the maintainer's direction)

> "Once all our plans are implemented, what other great features can you think of that we could add to make it
> really easy to work with git." / "Everything you've suggested needs capturing into plans" (maintainer, 2026-12-15)

Every feature here keeps the non-negotiables:
- git's pointers and staging area change only through the user's `git`;
- background reads use `Mode::Background`;
- every command is logged;
- every destructive action has a confirmation, and a preview where one is possible.

## Track N1: safety (nothing the user does is lost)

- **N1a. One undo timeline.** A panel listing every action the app took (from `CommandLog` together with the
  reflog), each with "Put it back". It covers dropped stashes (found again through `git fsck --unreachable`, or the
  stash reflog while it exists), deleted branches (reflog) and resets. Builds on `src/git/reflog.rs` undo/redo.
- **N1b. Preview before risky actions.** Before a rebase, reset, merge or force-push, show which commits move or are
  lost and which files will conflict, using `git merge-tree --write-tree` (no worktree changes), plus the reachability
  of the commits being dropped.
- **N1c. Safety refs.** Before every destructive action, write `refs/git-eze/backup/<time>-<action>` with the
  user's git (`git update-ref`, a user action). They are kept for 30 days (D2), listed in the undo timeline, hidden
  from the branch list, and can be cleared in Settings. This touches refs, so it needs the maintainer's decision (D1).
- **N1d. Force-push with lease by default** (`--force-with-lease --force-if-includes`), with a plain warning when
  the remote moved since the last fetch.
- **Landed (2026-12-16, `phase/25a-safety`, N1a to N1d, after Step 0's GitLab keyring default):**
  N1a `9346eb4`: the Timeline panel (toolbar, palette "toggle-timeline") from HEAD's reflog with times, dropped
  stashes (`git fsck --unreachable`), backups and the tab's own commands, "Put it back" as `reset --keep`,
  `git branch` or `git stash store`, confirmed; `git-eze-cli timeline list|put-back`. N1b `b8b1d30`:
  `git::preview` (lost, moved, conflicts through `git merge-tree --write-tree`, remote moved) in the confirmation
  of reset, merge, rebase and force-push; `git-eze-cli preview`. N1c `117433d`: backup refs
  `refs/git-eze/backup/<time>-<action>/<what>` (D4) inside each destructive write, hidden from branches and the
  graph, in the timeline, pruned after 30 days at a repository's first open per run, "Clear backups" in Settings,
  Advanced, and `timeline clear-backups`. N1d `d687c48`: `--force-if-includes` added, the remote-moved warning in
  the app and the command line. Gates green (528 + 21 tests). The app ran with throwaway `GIT_EZE_*_DIR` folders
  and stayed up; the command line's timeline, preview and backup were checked on a scratch repo. **Owed:**
  screenshots of the Timeline panel, a preview confirmation and Settings' Backups row (screen capture fails in
  these sessions: CopyFromScreen "handle is invalid", 2026-12-16). Built later on `next/0.1.2`: a backup of HEAD before a merge (`Repo::merge`, action `merge`). Also built there: the rebase conflict preview replays commit by commit and names the commit it stops at
  (`Preview::stops_at`; git before 2.40 keeps the whole-branch merge).

## Track N2: everyday ease

- **N2a. Stacked branches.** Mark a chain of branches as a stack, rebase the whole stack in one action
  (`git rebase --update-refs`), push all of it, and open one change request per layer through `Forge` (each one
  based on the layer below).
- **N2b. Drag-and-drop in the graph.** Drop a branch label onto another branch or commit: a menu offers merge,
  rebase or cherry-pick, each with the N1b preview, then a confirmation.
- **N2c. Staging single lines**, including from a side-by-side diff. A partial patch is built and applied with
  `git apply --cached` (the existing hunk path, made finer).
- **N2d. "What happened here?" panel.** For a file or a selected line: blame, the line's history
  (`git log -L`), and the change request that introduced it (through `Forge`), in one place.
- **N2e. Next-step suggestions in the command palette.** Based on the repo's state: behind the remote → "Pull";
  conflicts → "Open the resolver"; a rebase in progress → "Continue / Abort"; detached HEAD → "Create a branch
  here". Pure function from repo state to suggestions, with tests.
- **N2f. Saved views.** Named sets of graph filters per repo ("my branches", `release/*`, "last week"), switchable
  from the toolbar.
- **N2g. Commit message help.** A conventional-commit type picker, an issue key prefilled from the branch name
  (`feature/ABC-123-x` → `ABC-123: `), message templates (`commit.template`), and AI when it is on
  (`plans/ai-assist.md`).
- **N2h. Bisect with a guide.** Start from two commits in the graph, mark each step good or bad (or skip), see
  progress and the remaining range in the graph, and optionally give a test command for `git bisect run`.

- **N2i. Whitespace and word-level diffs** (maintainer, 2026-12-15; built straight after the simplicity work). A
  toggle in every diff view, Show whitespace changes / Ignore whitespace, remembered per repo. It covers
  `-w` (ignore all), `--ignore-space-change`, `--ignore-blank-lines` and `--ignore-cr-at-eol` under "More". The
  changed words inside a modified line are highlighted, by pairing removed and added lines in a hunk and diffing
  them word by word: a pure function with tests, or `git diff --word-diff=porcelain` where that is simpler to parse.
  It works in unified and split views, staging, commit details, compare and file history. Staging stays correct
  while whitespace is ignored: stage from the full patch, or turn line staging off with a plain note while ignoring.
  **Landed** (2026-12-15, `phase/20a-diff-view`): Ignore whitespace in every diff header, the other three under
  More, remembered per repo; word highlights (Words / Letters / Lines) in unified and split; line and hunk staging
  turn off with a note while anything is hidden. Seen running: unified, split, words, whitespace on and off, a
  1500-line diff scrolling, selection staged, dark, light, 150%. Not seen: sideways scrolling by eye.

- **N2j. Diff header: icon buttons with tooltips** (maintainer, 2026-12-15; next after the rename). Unified / Split,
  Words / Letters / Lines, Ignore whitespace, More, Find, Close and the staging actions become compact icon buttons
  (ghost variant) with tooltips naming each, using the icons map. Choices stay grouped in a segmented control, and
  the chosen one stays visible. Nothing is lost when narrow: the header stays on one row.
- **N2k. Show invisible and unusual characters** (maintainer, 2026-12-15). As code editors do, characters a person
  can't see or could mistake are drawn as a small box outlined in warning yellow, with a tooltip naming the
  character and its code point. That covers zero-width space, joiner and non-joiner, BOM, non-breaking space, other
  Unicode spaces, bidirectional controls (the "trojan source" ones), control characters and confusable homoglyphs in
  ASCII-looking text. One pure classifier with tests. It works in the diff, blame, file view and the editor, with a
  setting to turn it off, and is on by default.
  - **Landed (2026-12-15, `phase/21a-diff-polish`, N2j + N2k, after merging 13g SHA-256 and the CI learnings):**
    N2j: `ui::button::{icon, icon_segmented}`; the diff header, hunk and selected-line staging buttons are ghost
    icons with tooltips from `strings.rs`; the one-row sideways scroll stays as a last resort. N2k: `app::unusual`
    (pure, tested) and `ui::unusual::line`, in the diff (so the file view) and blame, setting
    `show_unusual_chars` under Appearance, on by default. Not done then: the editor (built with N2l), the
    conflict view (built later on `next/0.1.2`: each card's two versions box unusual characters line by line, and
    `app::unusual::layout` notes mixed or differing line endings and tab/space indentation under the card). Unverified: no screenshots (the screen was locked, PrintWindow returned black), so the header at
    narrow widths, the tooltips, the boxes in dark and light, and the box height within a diff row are owed.
- **N2l. Edit a file in place, with basic autocomplete** (maintainer, 2026-12-15).
  - An "Edit" action on a working-tree file (from staging, the file tree or blame) opens it in an editor pane,
    using gpui-kit's code editor if suitable, otherwise our own.
  - Save writes the file. The watcher then refreshes staging and the diff. Unsaved changes ask before closing.
  - Extremely basic autocomplete: words already in the file and in other open files, offered as you type, accepted
    with Tab or Enter. No language server.
  - Large and binary files are refused with a plain note. Line endings and encoding are kept as they are.
  - Only working-tree files can be edited, never git's own files. "Open in external editor" is also offered.
  - **Landed (2026-12-16, `phase/21b-edit`, stacked on `phase/21a-diff-polish`):** gpui-kit's code editor (line
    numbers, syntax colours from the extension) in place of the diff, from a file row's menu (staging and a
    commit's list), the diff and blame headers' pencil, a blame line's menu and Ctrl+E in the diff; Back to the
    diff. `app::file_edit` is the only writer: refusals (outside the work tree, `.git`, missing, over 2 MB,
    binary, non-UTF-8) as one line; atomic save; CRLF/LF and BOM kept (a mixed file gets its more common ending).
    `app::autocomplete` (pure, tested): up to 8 words from this and other open editors after two characters,
    exact-case prefix then frequency; Tab or Enter accepts, Escape dismisses. Ctrl+S saves; an Unsaved badge;
    Save / Discard / Cancel before another file, a tab switch, close or move, or the window closing. N2k in the
    editor: unusual characters framed by the kit's range decorations (a zero-width one has nothing to frame and
    no tooltip). "Open in external editor": `core.editor` as an argument vector, else the OS default.
    Verified: the gates (fmt, clippy, 360 tests), the release build launched on a throwaway repo. Owed: every
    screenshot (the editor, completion open, the leave prompt): the screen was locked and PrintWindow returned
    black, so nothing was driven or looked at, including Tab-accept, Escape going back and the rebound Ctrl+Z.
    Not done: reloading a clean editor when the file changes on disk; a save does not check whether the file
    changed on disk since it was opened.

- **Landed (2026-12-16, `phase/26a-ease`, N2a to N2h, from `phase/25a-safety`):**
  `1704e7e` N2e + N2b + N2c (one commit: they share the keymap, strings and CLI files). N2e: `app::suggest`
  (pure) puts "Suggested: ..." first in the palette while nothing is typed (resolve, continue, abort, a branch
  for a detached HEAD, commit, pull, push); new commands open-resolver, continue-operation, abort-operation;
  `git-eze-cli suggest`. N2b: a refs cell drags its first local branch onto another row; `app::drop::choices`
  offers merge, rebase or cherry-pick on the checked-out branch only (D5), each through the N1b preview
  (`Risky::CherryPick` added, `preview cherry-pick`) and a confirmation. N2c: Shift+Up/Down over changed lines,
  `s` stages (unstages in a staged diff), the diff menu item, both layouts; `stage|unstage PATH --lines A-B`
  (`Repo::stage_lines`). `7fcc821` N2a: `git::stack` (stacks in `RepoPrefs::stacks`, D6), detect, rebase with
  `--update-refs` after a backup of each branch, push with a lease, one change request per layer through
  `Forge`; branch menu items; `git-eze-cli stack`. `187c628` N2g: `app::commit_help`, the commit box's Help menu
  and Ctrl+Alt+T type list, issue key from the branch, `commit.template` into an empty description;
  `commit-help`. `6da827c` N2f: `app::views` (patterns with `*`, the last N days), the graph bar's Views menu,
  the palette; `git-eze-cli view`. `fbc66b5` N2d: `git::why` (`git log -L`, the merge that brought a commit in,
  `(#N)` squashes), the panel from blame, the diff menu and Alt+W; `git-eze-cli why`. `8459819` N2h:
  `git::bisect`, two commit menu picks start it, a banner with Fine / Has the problem / Skip / Run a test / Stop,
  tinted rows; `git-eze-cli bisect`. Gates green after each item (563 unit + 28 CLI tests at the end). The app
  ran with throwaway `GIT_EZE_*_DIR` folders and stayed up. **Owed:** every screenshot (palette suggestions, the
  drop dialog, line staging by key, the stack menu, the Help menu, the Views menu, the why panel, the bisect
  banner): screen capture fails here (CopyFromScreen "The handle is invalid", 2026-12-16), so nothing was
  driven or looked at. Not built: AI in N2g (the AI button already does it), a drop between two branches
  neither of which is checked out. Built later on `next/0.1.2`: the bisect's remaining range shaded faintly in
  the graph (`Bisect::range`, `git rev-list <bad> --not <good>...`); not seen on screen.

## Track N3: teams and large repos

- **N3a. Review in the app.** A change request's diff with inline comments, suggested changes, approve or request
  changes, and checks shown on graph rows, all through `Forge`.
- **N3b. Notifications.** Review requested, a check failed, your change request merged. Polled through `Forge` in
  the background at a calm rate (D3). Shown in a bell panel and optionally as OS notifications.
- **N3c. Large monorepos.** Sparse checkout (cone mode) and partial clone (`--filter=blob:none`) in the UI, plus
  `core.fsmonitor` and `feature.manyFiles` suggestions with an explanation. These change config only with a
  confirmation, through the user's git.
- **N3d. Commit signing.** Set up SSH or GPG signing (detect keys, offer the `git config` commands, run them with
  confirmation). Verified marks in the graph and commit panel (`%G?` in the log format).
- **N3e. Workspaces.** A named set of repos opened together, with fetch-all and a status overview across them
  (branch, ahead/behind, dirty).
- **Landed (2026-12-16, `phase/27a-teams`, N3a to N3e):** N3a `136cb03`: `Forge` gains `review_comments` and
  `add_review_comment` behind a new `inline_comments` capability (GitHub through `gh api`; others off, D9); a pull
  request's file opens in our own diff view and Alt+C / Alt+S comment on the selected lines or suggest a change
  (a `suggestion` block); the pull request view lists its comments on lines; approve and request changes follow
  `reviews`; checks show on graph rows (`GithubState::checks_of`); `pr comments|comment|review`. N3b `817cb68`:
  notifications from comparing reads of the open change requests (`app::notify`, D8), every 5 minutes and on focus
  (D3), rate-limit aware; the bell ("Alerts") in the toolbar; system notifications a setting, off by default;
  `notifications list`. N3c `827a8e2`: `git::large`: sparse checkout in cone mode ("Choose folders to check out"),
  "Make git faster in this repository" (`core.fsmonitor`, `feature.manyFiles`, each confirmed, `git config
  --local`), a quiet line when a large repository opens, partial clone and a sparse start under the clone dialog's
  More options; `sparse`, `tune`, `repo clone --partial --sparse`. N3d `6756b53`: `git::signing`: SSH and GPG keys
  found, the config commands under Details and in the confirmation, this repository by default (D10); locks on
  graph rows and a line in the commit panel from `%G?`; `signing status|keys|setup|check`. N3e `aad609c`:
  workspaces (code word "repo set", D7): saved from a window's tabs, opened together, a status overview with Fetch
  all; `workspace list|save|remove|status|fetch`. Gates green (587 + 31 tests). The app ran with throwaway
  `GIT_EZE_*_DIR` folders and did not fail; screen capture fails here (CopyFromScreen "The handle is invalid"), so
  screenshots of the bell, the review diff, the sparse and signing dialogs and the workspace overview are owed.
  Built later on `next/0.1.2`: line comments for GitLab (`glab api` discussions), Azure DevOps (`az devops
  invoke` threads) and Gitea (`tea api` reviews), each tested on its fake CLI; comment markers beside their lines
  in the diff; answering a thread (`Forge::reply_review_comment`, `review_replies`: GitHub, GitLab, Azure DevOps;
  Gitea's API cannot), the Reply button and `pr reply`; `workspace open NAME` through the control channel
  (`Request::WorkspaceOpen`, one window, exit 7 without the app). Not checked against the real providers; the diff markers
  and Reply button not seen on screen.

## Order

N1 first: safety makes every later feature less risky. Then N2a, N2b, N2c and N2e, the daily wins. Then N3, which
needs `Forge` (`plans/forges.md` F0). Each item is its own phase. It is sized so it can be reviewed alone, and
comes with its tests, docs and screenshots.

## Maintainer decisions

### D1. May the app write its own backup refs before destructive actions?

status: answered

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

status: answered

**Evidence:** git keeps unreachable reflog entries 30 days by default (`gc.reflogExpireUnreachable`).

- **A. 30 days, then removed on the next app start (recommended).** Example: last month's backups disappear by
  themselves. Drawback: an old mistake found later can't be undone from them.
- **B. Until the user clears them.** Example: nothing goes away unless asked. Drawback: they build up over time.

**Recommendation:** A, because it matches git's own default for unreachable work.

**Answer:** A, 30 days (maintainer, 2026-12-15, given with D1).

### D3. How often may notifications check the provider in the background?

status: answered

**Evidence:** Each check is a provider CLI call (`gh api`), counted against the account's rate limit (5,000 an
hour for GitHub with a token).

- **A. Every 5 minutes while the app is open, and on window focus (recommended).** Example: a review request shows
  within a few minutes. Drawback: a few hundred calls a day per account.
- **B. Only on window focus and on manual refresh.** Example: you see it when you come back to the app. Drawback:
  slower to notice.

**Recommendation:** A, because it is fast enough to be useful and well inside the limits.

**Answer:** A, every 5 minutes and on focus (maintainer, 2026-12-15).

### D4. Should a backup ref's name also say what it saved?

status: answered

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

status: answered

**Evidence:** N2b's menu offers merge, rebase or cherry-pick only when the dragged or the target branch is the
checked-out one (`src/app/drop.rs`, `choices`); dropping `a` onto `b` while on `main` shows "Nothing to do there".

- **A. Only act on the checked-out branch (recommended, built).** Example: drag `main` onto `feature` to rebase
  it; drag `feature` onto `main` to merge. Drawback: rebasing `a` onto `b` from `main` needs a checkout first.
- **B. Also offer "Rebase a onto b", checking `a` out.** Example: the drop runs `git rebase b a`, leaving `a`
  checked out. Drawback: a drop silently changes which branch is checked out.

**Recommendation:** A, because a drop should never move the user to another branch unasked.

**Answer:** "If we're aiming it to be a merge, then offer the option of switch checkout and merge, rebase, or cancel" (maintainer, 2026-12-16): dropping a onto b with neither checked out offers "Check out b and merge a", "Rebase a onto b" (checks out a) and Cancel.

### D6. Where should a stack of branches be remembered?

status: answered

**Evidence:** N2a needs the list of branches in a stack between runs. git has no such idea; `git rebase
--update-refs` works from the top branch alone (`src/git/stack.rs`).

- **A. In the app's settings, per repository (recommended, built).** Example: `RepoPrefs::stacks` in the
  settings file; the command line reads the same file. Drawback: another clone or another tool does not see it.
- **B. In git's config (`branch.<name>.stackParent`).** Example: each branch names the one below it. Drawback:
  the app would write git's config, which the non-negotiables keep to the user's git.

**Recommendation:** A, because it keeps git's config untouched.

**Answer:** B, git config (`branch.<name>.stackParent`, written by the user's git) (maintainer, 2026-12-16), after the downsides were explained. Needs the non-negotiable on git config amended for this key.

### D7. What should the code call a workspace (a named set of repositories)?

status: answered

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

status: answered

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

status: answered

**Evidence:** GitHub's comments on lines go through `gh api repos/{repo}/pulls/{n}/comments`; glab, az and tea
have no line-comment command with machine output, so each would need its own REST call through `glab api`,
`az devops invoke` or none (`src/forge/mod.rs`, `inline_comments`).

- **A. GitHub now, the others when wired (recommended, built).** Example: on GitLab the "Comments on lines" section
  and Alt+C are hidden. Drawback: GitLab users review lines on the website for now.
- **B. Wire GitLab through `glab api` in this phase too.** Example: Alt+C works on a merge request. Drawback: more
  untested REST shapes now.

**Recommendation:** A, because each provider's shape needs its own fixtures before it is offered.

**Answer:** A (maintainer, 2026-12-16).

### D10. Where does "Set up commit signing" write its settings by default?

status: answered

**Evidence:** `git config --local` changes one repository; `--global` changes every repository of the user
(`src/git/signing.rs`, `setup_commands`).

- **A. This repository, with a tick for all repositories (recommended, built).** Example: signing is on in this
  clone only unless "For all my repositories" is ticked. Drawback: a second repository needs the same steps.
- **B. All repositories by default.** Example: one setup signs everywhere. Drawback: the app changes the user's
  global git config with one click.

**Recommendation:** A, because a change outside the open repository should be asked for, not assumed.

**Answer:** A (maintainer, 2026-12-16).
