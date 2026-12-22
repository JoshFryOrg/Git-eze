---
area: app
---

# Git-eze: "a Git client that feels familiar, made easy"

The app itself: the toolkit, scope, forges, josh, releases and accounts. The rules live in `rulebook/`; the
familiar-layout direction is `rulebook/ui.md`. The plan `git-eze` (phases 1-15) was closed on 2026-12-17 with
0.1.3; its progress log is in the history of `plans/git-eze.md`. What still wants a person at the window is in
`docs/manual-checks.md`.

## Decisions

### D1. Which GUI toolkit? status: applied

**Answer:** GPUI (Zed's GPU-accelerated UI framework). Applied as the single crates.io dependency
`gpui-kit = "1.0"` (longbridge's own crate, published 2026-12-14, which re-exports `gpui` 0.3.0 from crates.io and
`gpui-component` as `gpui_kit::component`). *Corrected during phase 1:* the plan first said git-pinned `gpui` and
called `gpui-kit` a third-party middleman; both were wrong by build day (`gpui` is on crates.io, and `gpui-kit`
is the official longbridge wrapper its examples use). GPUI is pre-1.0, so the version is moved deliberately, in
its own commit, with the app run after. Source: https://github.com/longbridge/gpui-component (checked 2026-12-14).

### D2. Interactive rebase in v1? status: applied

**Answer:** Yes. Applied as phase 8 below and goal 6.

### D3. Which forges? status: applied

**Answer:** GitHub via `gh` only. Applied: no `Forge` trait; `src/github/` calls `gh` directly.

### D5. How should Git-eze use josh (Rust Innovation Lab, history filtering)?

status: answered

**Evidence:** josh shows one folder (or a combination of folders) of a repo as a repo of its own with full history,
and writes changes back. MIT, joined the Rust Innovation Lab 2026-10-01, latest release r26.12.04, builds on Windows.
Library `josh-core` 26.8.28 (on `gix`, not libgit2); CLI `cargo install josh-cli --locked --git
https://github.com/josh-project/josh.git` (github.com/josh-project/josh, josh-project.dev/docs, crates.io).

- **A. Use the user's `josh` CLI when installed, like `gh` (recommended).** Example: right-click `frontend/` and
  pick "Open folder as its own repo" to see only its history and commit there. Drawback: needs josh installed.
- **B. Build `josh-core` into the app.** Example: the same, with nothing to install. Drawback: breaks "git work
  runs the user's git", bypasses the command log, a second git engine in the binary.
- **C. Not in v1.** Example: no josh features until after release. Drawback: loses a monorepo feature.

**Recommendation:** A, because it matches `gh`, every command shows in the command log and nothing touches `.git`.

**Answer:** "If it'd add benefit, then we should use it within our app" and "i.e., if it'd benefit all users and
we can use it as standard, then compile it into the app and use it" (maintainer, 2026-12-14).

**Applied as:** option B, scoped. `josh-core` (gix-based, MIT; confirm the crates.io licence field, shown as
"non-standard", against the repo's LICENSE before adding it) is compiled in ONLY for filtered history views: "Open
folder as its own repo", combined folder views, "Split folder into a new repo" and folder-scoped history. Everyday
git stays on the user's `git`. Every josh operation is logged in the `CommandLog`. Git-eze never edits git's
pointers or staging area itself (refs, HEAD, index, config); those change only through the user's git. `josh-core`
may add objects to the user's object store and keep its own private refs under `refs/josh/`, which never show as
branches and which the app can clear. Reason: objects are content-addressed and append-only, so adding them cannot
damage existing data and git's own gc removes unreferenced ones; a separate copy would double disk use and make the
first open slow on large repos; editing refs or the index by hand risks lock races with the user's terminal and
breaks on newer ref formats (reftable, worktrees). Rules amended in `AGENTS.md` and `rulebook/git-integration.md`.
Built in phase 12b (below), not before; the dependency is not added yet. **Superseded by D10 (2026-12-15):** the `josh` program replaces `josh-core`; the `refs/josh/` rule stands.

### D6. When a commit is stopped by a hook, should the banner name the exact hook that failed?

status: applied

**Answer:** A, name the installed commit hooks (maintainer, 2026-12-15). Landed as built in phase 7b
(`hooks::blocking_hooks`).

### D7. Should "Interactive rebase from here" include the commit that was right-clicked?

status: applied

**Answer:** A, start after it, as git does (maintainer, 2026-12-15). Landed as built in phase 8
(`Workspace::rebase_from_here`).

### D8. Should "To review" also list pull requests where one of your teams is asked to review?

status: applied (phase 10c, branch `phase/10c-11c-filter-pin`: `github_state::filter_prs`, `Settings::repos`)

**Answer:** "Allow filtering to either you're assigned to it, you need to review it, or all" (maintainer,
2026-12-15). To build (phase 10c below): the pull request list gets a three-way filter, Assigned to you /
Review requested from you / All. Team requests stay out of "Review requested" (one more GitHub read per refresh);
All shows them.

### D9. What should "Pin to left" do in the graph?

status: applied (phase 11c, branch `phase/10c-11c-filter-pin`: `graph::Layout::pinned`, branch menu)

**Answer:** A, keep the pinned branch's line in the leftmost lane (maintainer, 2026-12-15). To build (phase 11c
below): `graph::Layout` reserves lane 0 for the pinned branch's first-parent chain; "Pin to left" / "Unpin" on
the branch menu, saved per repo.

### D10. The josh library can't be installed as published; how should folder views go ahead?

status: answered

**Evidence (web search, 2026-12-15):** josh r26.12.04 (2026-12-08) still needs `gix` 0.86, which needs `bisync`,
withdrawn by its author on 2026-08-24 (gitoxide issue #2939); gitoxide dropped it from 0.87.1, and josh's update
PR #2655 was open with failing checks. Both the crates.io release and the git tag fail to resolve (scratch crate).
josh publishes release binaries with SHA-256 files (Windows x64 and arm64, macOS arm64; no Linux asset in
r26.12.04).

**Answer:** "Can we build our program to instead use the Josh CLI as we know that'll just have releases. We
should also then have an easy way to update to the latest git, gh, josh CLIs. And a way to check for upgrades on
our project itself. This project will be private so it'll require gh to be able to upgrade." (maintainer,
2026-12-15). To build: phase 12b on the `josh` program, and phase 13c (updates). Clarified the same day: "I'm not saying to build them into the app, install the cli but also work without
josh also": nothing is compiled in; the app offers a one-click install of the josh program (and updates it), and
everything except folder views works the same with no josh at all. Rules amended in `AGENTS.md`,
`rulebook/git-integration.md` and `rulebook/network-and-privacy.md`.

### D11. Should every window share one copy of a repository's state, or only its watcher and refreshes?

status: applied

**Answer:** A, keep separate copies (maintainer, 2026-12-15). Landed as built in phase 13b (`app::hub::Hub`).

### D12. How do the stacked phase branches reach `develop`?

status: answered

**Answer:** Wait for the visual checks (maintainer, 2026-12-15): no pull request until phases 7 to 13 have been
seen running and what is wrong is fixed.

### D13. Folder views keep a separate copy of the repository's files; is that acceptable?

status: applied

**Answer:** A, the app's own copy (maintainer, 2026-12-15). Landed as built in phase 12b (`src/josh/`, views under
`<data>/josh-views/`).

### D14. How should Git-eze's own release files be named and packed?

status: applied

**Answer:** "Windows installer (.msi)" (maintainer, 2026-12-15), not the zip first built. Landed in phase 13e:
Windows downloads `git-eze-<version>-<target>.msi` (`x86_64` and `aarch64`) with `<asset>.sha256` through gh,
checks the SHA-256, and after a confirm starts `msiexec /i <file> /passive` (through `cmd /c start`, via `Runner`)
and quits; the user reopens Git-eze when it finishes. macOS and Linux keep `git-eze-<version>-<target>.tar.gz`
and the in-place swap. Phase 14 must build that MSI (see phase 14).

### D15. How should Git-eze use a different GitHub account for one repository without changing the account your terminals use?

status: applied

**Answer:** B, a separate gh config folder per account (maintainer, 2026-12-15). Landed as built in phase 13d
(`src/github/accounts.rs`, `gh-accounts/<n>` under the data folder); phase 13e adds the top-bar switcher and the
opt-in terminal follow.

### D16. How should the Linux runner get gpui's Windows shaders?

status: applied

**Answer:** B, "Compile on Linux" (maintainer, 2026-12-15), replacing the committed `.cso` files first built.
Landed in phase 14a: `packaging/Dockerfile` builds vkd3d-shader's `vkd3d-compiler` at commit `3d46308`
(`VKD3D_COMMIT`, a hand pin in `rulebook/dependencies.md`), and `package.sh` compiles the 16 shaders (vs_4_1 /
ps_4_1, DXBC) from the HLSL in the `gpui_renderer_d3d11` crate `Cargo.lock` picks, with the module list read from
its `build.rs`. Why a commit: Debian's package is 1.2 (no HLSL), and release 1.19 rejects `SV_ClipDistance`
("E5013: Invalid semantic", gpui's sprite shaders); master accepts it. dxc was not used: it emits DXIL (SM 6),
which Direct3D 11 does not load. Proof: all 16 blobs are DXBC (larger than fxc's, 448 to 16172 bytes against 456
to 11196); the exe from the MSI drew a repository (text, pictures, graph lines, borders) on this machine.

### D17. Should the installer reopen Git-eze after an update?

status: answered

**Evidence:** An update on Windows runs the `.msi` through `msiexec` after the app quits (`updates::start_installer`,
D14); `msiexec` has no relaunch of its own, so the confirm tells the user to reopen it. The installer is built
from `packaging/windows/git-eze.wxs`, and the installer already shows progress, a finished screen and a failure
screen (the UI skill's maintainer corrections).

- **A. A "Launch Git-eze" box ticked on the finished screen (recommended).** Example: after an update the
  installer's last screen has "Launch Git-eze" ticked; Finish opens the app. Drawback: a custom action in the
  `.wxs` to keep working across WiX releases.
- **B. Keep it as it is.** Example: the confirm says "Git-eze closes to install the update; open it again
  when the installer finishes". Drawback: one more step for every update.

**Recommendation:** A, because every update otherwise ends with the user hunting for the app.

**Answer:** A (maintainer, 2026-12-21): a ticked "Launch Git-eze" box on the installer's finished screen.

## Feature map (2026-12-14, where each feature was built)

The maintainer named the reference client as the goal and the AGPL reference client's feature list as a
checklist for local and GitHub features. Its source is AGPLv3: ideas only, no code. Where each lands:

| Feature | Phase |
| --- | --- |
| Commit graph, paging, scrollbar, middle-click scroll | 3 (done) |
| Diffs unified/split with syntax colours, file tree, author pictures, commit copy menu | 4 (done) |
| Stage/unstage/discard file, hunk, line; amend; commit & push; .gitignore from menu; skip hooks | 5 |
| Branch/tag/remote management, pull modes, force-with-lease, prune, background fetch, clone | 6 (done; remote URL editing, prune merged, compare branches moved to 7/11) |
| Commit menu writes (checkout, branch/tag here, reset, revert, cherry-pick, reword, squash, drop), stash, patches | 7 |
| Interactive rebase, autosquash | 8 |
| Conflict resolution | 9 |
| Pull requests, checks, issues, GitHub links, clickable ids and URLs | 10 |
| Search, filters, history modes, compare revisions, browse at commit, blame, file history | 11 (done; first-parent / merges-only, browse at commit, whole-word search moved to 13) |
| Git hooks shown: live output, failing hook named, retry / skip hooks, hooks list | 7b |
| Worktrees first-class (panel section, create from menus, switch, remove/lock/prune), submodules, bare repos | 12 |
| Git LFS full: detect and install, track/untrack, real content in diffs, locking, storage | 12 |
| Tabs, palette, keyboard navigation, themes, scaling, diff search and word highlights, image diffs | 13 |
| Multiple windows: new window, open in new window, tab drag-out, shared per-repo state, session restore | 13b |
| Built-in terminal (maintainer, 2026-12-22: "We should add a built-in terminal.", reversing "out of scope") | 0.1.6, phase 14 (done) |
| Out of scope for now: git-annex, Markdown/Mermaid previews, permalinks to forges other than GitHub, cloud patches | - |
