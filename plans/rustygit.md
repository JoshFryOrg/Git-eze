# RustyGit: a desktop Git client in Rust

status: phases 1-6 built (2026-12-14). Phases 1-3 on `phase/1-skeleton` (pushed); phase 4 on `phase/4-diffs`;
phase 5 on `phase/5-staging`; phase 6 on `phase/6-branches`; phase 7 and 7b on `phase/7-history`; phase 8 on
`phase/8-rebase`; phase 9 on `phase/9-conflicts`; phase 10 on `phase/10-github`; phase 11 on `phase/11-explore`; phase 12 on `phase/12-worktrees`; phase 12b on `phase/12b-josh`; phase 13 and 13b on `phase/13-polish`; phase 13c on `phase/13c-updates`; phase 13d on `phase/13d-accounts`; phase 13e on `phase/13e-switcher`. Next: phase 14 (release). D13, D14 and D15 are applied. The phase list was widened on 2026-12-14 to cover the features of
the reference clients (see "Feature map"). See "Progress" below.
branch: one branch per phase, `phase/<n>-<name>`, stacked; their PRs go into `develop` in order (`phase/1` first),
and `main` only receives releases from `develop` (maintainer's decision, 2026-12-14).
supersedes: nothing.

## Why (the maintainer's direction)

> "A rust implementation of the reference client. The main difference to the reference client is I don't want to need to login with
> GitHub, instead it should use my git and gh CLI."

So: a fast, native, graphical Git client with the everyday features of a full-featured desktop tool (commit graph,
staging, branches, merge/rebase, stashes, conflicts, pull requests), but **no accounts, no OAuth, no tokens held
by the app**. Every Git operation runs the user's own `git`; every GitHub operation runs the user's own `gh`.
Whatever `git config`, credential helper, SSH agent, signing key, hooks and `gh auth` already do on this machine,
RustyGit does too, with nothing to set up.

It is its own product: its own name, layout, colours and icons. It takes the *kind* of features such clients
have, not any product's branding or visual design.

The positive case for shelling out rather than linking a Git library: identical behaviour to the terminal
(hooks, `includeIf`, LFS, signing, credential helpers, `safe.directory`), zero credential handling in our code,
and anything the app does can be reproduced by pasting the command it logged. The counter-weight: process spawn
cost and output parsing. The plan keeps that in check by batching reads (one `git log` for the whole graph page,
one `git status --porcelain=v2 -z` per refresh) and parsing only machine formats (`-z`, `--porcelain=v2`,
`--format` with NUL separators, `gh --json`), never human output.

## Goals

1. Open any local repository (picker, recent list, or `rustygit <path>`) and show its commit graph: lanes,
   branch/tag/remote labels, HEAD, stashes; scrolls smoothly through 100k+ commits (paged loading).
2. Show working-tree changes; stage/unstage/discard whole files, hunks and lines; write and amend commits.
3. Diffs: unified and side-by-side, with syntax highlighting, for working tree, index and any commit.
4. Branches and tags: create, checkout, rename, delete, push, track; fetch/pull/push with progress shown.
5. Merge, rebase, cherry-pick, revert, reset (soft/mixed/hard with confirmation).
6. Interactive rebase: reorder, squash, fixup, reword, edit, drop commits in a list; pause on `edit` and
   conflicts, then continue/skip/abort.
7. Stash: save (with message, include untracked), apply, pop, drop, view.
8. Conflicts: list conflicted files, take ours/theirs per file or hunk, mark resolved, continue/abort.
9. GitHub via `gh` only: list/view/check out/create PRs, see checks and review state; list issues. If `gh`
   is missing or not authenticated, GitHub panels say so and how to fix it (`gh auth login`); everything else
   works.
10. Every command the app runs is shown in a command log panel, copyable, with its exit code and stderr.
11. Runs on Windows, macOS and Linux. Out of scope for v1: anything listed under "Out of scope".

## Decisions (made)

- **No login, ever.** The app stores no tokens and makes no network calls of its own. Network happens only
  inside `git` and `gh` child processes.
- **Git through the `git` CLI only**, not libgit2 or gitoxide, for the reasons above. Reads may be revisited
  only with a measured reason (a recorded benchmark), as a later decision.
- **GitHub through the `gh` CLI only**, using `--json` output. No GitHub REST client in our code.
- **Code lives under `src/`**, as asked. One Cargo package at the repo root (`Cargo.toml`, `src/main.rs`),
  modules below `src/`. A workspace split is not done until there is a reason.
- **Commands are argument vectors, never shell strings.** `std::process::Command` with args; user text (commit
  messages, branch names) goes in as an argument or via a temp file (`git commit -F`), never interpolated.
  Branch names are checked with `git check-ref-format --branch` before use.
- **Destructive actions confirm** (hard reset, discard, force push uses `--force-with-lease` only, delete
  unmerged branch).
- **Everything should feel really simple and usable** (maintainer's direction, 2026-12-14): every action is
  reachable where a user expects it (right-click, toolbar, shortcut); one clear confirm for anything destructive,
  naming the thing; plain-words errors with the next step offered (retry, open terminal, show output); no settings
  needed for common work, sensible defaults; progress for anything slow. Each phase's proof includes a short "is it
  simple" check: run the action cold, with no docs.
- **Long operations never block the UI**: every command runs on a worker; the UI shows progress and can cancel
  (kill the child) where Git allows.

## Maintainer decisions (answered 2026-12-14)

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

### D5. How should RustyGit use josh (Rust Innovation Lab, history filtering)?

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
git stays on the user's `git`. Every josh operation is logged in the `CommandLog`. RustyGit never edits git's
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

### D14. How should RustyGit's own release files be named and packed?

status: applied

**Answer:** "Windows installer (.msi)" (maintainer, 2026-12-15), not the zip first built. Landed in phase 13e:
Windows downloads `rustygit-<version>-<target>.msi` (`x86_64` and `aarch64`) with `<asset>.sha256` through gh,
checks the SHA-256, and after a confirm starts `msiexec /i <file> /passive` (through `cmd /c start`, via `Runner`)
and quits; the user reopens RustyGit when it finishes. macOS and Linux keep `rustygit-<version>-<target>.tar.gz`
and the in-place swap. Phase 14 must build that MSI (see phase 14).

### D15. How should RustyGit use a different GitHub account for one repository without changing the account your terminals use?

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

## Progress

| Phase | State | Where |
| --- | --- | --- |
| 1. Skeleton | done | branch `phase/1-skeleton` |
| 2. Open repo + status | done | same branch |
| 3. Commit graph | done | same branch |
| 4. Diffs, author pictures, file tree, commit menu | done | branch `phase/4-diffs` |
| 5. Staging and committing | done | branch `phase/5-staging` |
| 6. Branches, tags, remotes | done | branch `phase/6-branches` |
| 7. History operations, 7b. Hooks made visible | built; running-app check owed (see below) | branch `phase/7-history` |
| 8. Interactive rebase (+ phase 7's deferrals) | built; running-app check owed (see "Owed visual checks") | branch `phase/8-rebase` |
| 9. Conflicts | built; running-app check owed (see "Owed visual checks") | branch `phase/9-conflicts` |
| 10. GitHub via `gh` | built; running-app check owed (see "Owed visual checks") | branch `phase/10-github` |
| 11. History power (search, filters, file history, blame, compare) | built; running-app check owed (see "Owed visual checks") | branch `phase/11-explore` |
| 12. Worktrees, submodules, LFS, bare repositories | built; running-app check owed (see "Owed visual checks") | branch `phase/12-worktrees` |
| 12b. Folder views with josh | built (D13 A applied); running-app check owed (see "Owed visual checks") | branch `phase/12b-josh` |
| 13. Workflow and polish, 13b. Multiple windows | built; running-app check owed (see "Owed visual checks") | branch `phase/13-polish` |
| 10c. Pull request filter, 11c. Pin to left | built; running-app check owed (see "Owed visual checks") | branch `phase/10c-11c-filter-pin` |
| 13c. Updates | built (D14 answered: MSI on Windows, landed in 13e); running-app check owed (see "Owed visual checks") | branch `phase/13c-updates` |
| 13d. Accounts per repo | built (D15 B applied); running-app check owed | branch `phase/13d-accounts` |
| 13e. Account switcher, MSI self-update (D14) | built; running-app check owed (see "Owed visual checks") | branch `phase/13e-switcher` |
| 13f. Platforms (Linux, macOS, other architectures) | built: platform audit, CI cross-builds; see "Platform support" | branch `phase/13f-platforms` |
| 13g. SHA-256 and future object formats | built: id audit, `git::oid`, both-format test runs; running-app check owed (settings row, josh greyed); see "Object formats" | branch `phase/13g-sha256` |
| 14 | not started | |
| 15. Look and feel | built; running-app checks partly done, rest owed (see "Phase 15") | branch `phase/15-look` |

### Phase 15: look and feel (2026-12-15)

Built: gpui-kit icons in toolbars and panels; four themes (RustyGit Dark default, RustyGit Light, Midnight, Paper;
`assets/themes/`, contrast checked by its generator); status colours and icons (`ui::status`); a tab menu and
moving any tab, welcome tabs included, to another window (a drag cannot cross windows on Windows: the source keeps
mouse capture, so dropping a tab on the body tears it off instead); "Loading" before a diff, parsed off the UI
thread; a collapsible changed-file tree, closed at first, with counts on folders, and Changed / All files;
ref labels expanding in place; collapsible left sections remembered per repo; panels and graph columns
resizable and remembered, columns chosen by right-click; the watcher ignores gitignored paths and git's own
noise (`app::watch_filter`: 592 commands in 60 s of ignored writes before, 0 after); the app icon (exe and
welcome); responsive breakpoints in `ui::layout` (rail, column drop, More menu, min window 800 x 560); automatic
`git commit-graph write --reachable` for slow repos (setting on by default); an Accounts section in Settings
(`github::signin`, `ui/workspace/signin.rs`); lane colours, curves, rings and tip tints in the graph.

Seen running (`scratchpad/look/shots`): themes, status icons, file tree counts, columns, sections, commit-graph
speedup on the 100k repo, tab menu and move to a new window, title-bar icon, widths 800 / 1280 / 1920 / 2560 and
1280 x 600, the Accounts section and its "Do it yourself" panel, all four themes.

Owed (not seen): ref-label hover, column right-click menu and drag, panel splitter drag, tree expand by click,
All files toggle, scrolling smoothness on the 100k repo, the Accounts actions themselves (sign in, sign out,
setup-git, other host: not run against the maintainer's real accounts on purpose), macOS / Linux looks.
| 14a. Release builds in CI (maintainer's request, 2026-12-15) | built: `release.yml`, `packaging/`, `RELEASING.md`, version 0.1.0; first real release (tag push) is the maintainer's; left: code signing, macOS, Windows arm64 | branch `phase/14a-release` |

### Object formats (phase 13g, 2026-12-15)

Maintainer's requests: "Make sure we support SHA256 repos also natively" and "be ready for future which may
introduce other commit formats".

- [x] `git::oid::ObjectFormat` (`Sha1`, `Sha256`, `Other { name, hex_len }`), read once by `Repo::open` in the
  same `rev-parse` call (`--show-object-format`); an unknown name's length comes from `git hash-object --stdin`.
  `Repo::abbrev` from `git rev-parse --short HEAD`; `oid::short(id, abbrev)`.
- [x] Audit: the 40-only checks in `log::parse`, `file_history::parse`, `blame::parse`, `search::parse_ids` and
  `search` whole-word filter, `submodule::parse_status`, `Search::id_prefix`, explore's `rev_name` and the
  links regex (7..=40) now accept any even hex length 40..=128 (`oid::is_full_id`). Status, refs, diff, patch,
  reflog, stash, conflict, worktree, rebase todo, LFS and compare were already field-split.
- [x] Tests: `oid::tests::parsers_take_ids_of_any_length` (40, 64, synthetic 96), a SHA-256 end-to-end test, and
  the whole suite runs against SHA-256 with `GIT_EZE_TEST_OBJECT_FORMAT=sha256`.
- [x] UI: "Object format" row on the repository settings page; folder views (josh) greyed with a reason outside
  SHA-1 (josh's git library builds SHA-256 only as an experiment).
- [ ] Short ids still sliced to 8 in the graph detail, commit menu and explore rows (`ui/workspace.rs`,
  `explore.rs::short`): left for after the UI pass to avoid conflicts; switch to `oid::short(id, repo.abbrev)`.
- [ ] Running-app check of the settings row and the greyed josh items on a SHA-256 repo.

GitHub hosts SHA-256 repositories in public preview since 2026-12-03 (secondary reports), so GitHub features are
not turned off for SHA-256; the hosting site refuses a push it cannot take and the app shows git's message.

### Platform support (phase 13f, 2026-12-15)

Maintainer's request: "make sure we also work on Linux, Mac and other architectures", by cross-building on the
org's one self-hosted x64 Linux runner (no hosted runners). "Linted" is `cargo clippy --all-targets -D warnings`.

| OS / arch | Compiled | Linted | Tested | Seen running |
| --- | --- | --- | --- | --- |
| Linux x86_64 | CI | CI | CI (`cargo test`, 237 tests) | no |
| Linux aarch64 | CI (`cargo build`, linked against Debian arm64 libs); release `.tar.gz` | CI | no (no arm64 machine or emulation) | no |
| Windows x86_64 (MSVC) | local | local | local | yes (maintainer's machine, earlier phases) |
| Windows x86_64 (GNU) | CI clippy; release build (`packaging/Dockerfile`, linked, packed as MSI) | CI | no | yes (release exe launched locally, 2026-12-15) |
| Windows aarch64 (MSVC) | no | no | no | no |
| macOS aarch64 / x86_64 | no | no | no | no |

Proof, `docker build -f ci/Dockerfile .` on Docker Desktop, warm cache: total 7m02s (apt layer 79s, cached on
later runs; image export 97s); fmt + clippy + test 93s; aarch64 clippy 16s; aarch64 build 112s; windows-gnu clippy
12s. Cold, the aarch64 clippy took 212s and the windows-gnu clippy 142s.

Why the rest is not checked (each tried, 2026-12-15):
- **Windows MSVC from Linux** (x86_64 and aarch64): `gpui` 0.3's build script panics `NotAttempted("llvm-rc")`
  (it compiles `resources/windows/gpui.rc`); past that, aws-lc-sys (rustls, through `ureq`) compiles C and needs
  the Windows SDK headers, which come only with Microsoft's licence (`cargo-xwin` downloads them and asks the user
  to accept it; MIT itself, but accepting Microsoft's terms is the maintainer's call, so not adopted).
- **Windows aarch64 locally**: `cargo check --target aarch64-pc-windows-msvc` stops in aws-lc-sys: no arm64
  `cl.exe` (the VS Build Tools here have only the x64 and x86 libraries; the "MSVC ARM64 build tools" component
  would add it).
- **macOS from Linux**: aws-lc-sys's C build runs `cc -arch arm64 -mmacosx-version-min=11.0`, which Debian's gcc
  rejects (`unrecognized command-line option '-arch'`; `CoreServices/CoreServices.h not available`). It needs
  Apple's clang and the macOS SDK (Xcode's licence permits Apple hardware only); gpui's own Metal shader build
  (`xcrun metal`) would come next. A Mac (or a macOS runner) is the only honest check.

Platform audit of `src/` (phase 13f): already handled before this phase: opening folders and links per OS
(`git::ops`), the hook executable bit, the rebase sequence editor's `sh` quoting, `chmod 755` after unpacking josh
and after the self-update swap, `tar` (System32's on Windows, `tar` elsewhere), asset names for every
`<arch>-<os>` target, config/cache/data folders through `directories`, `Cmd` on macOS in the keymap
(`keymap::MOD!`), the app staying open with no windows on macOS. Fixed: the gh login terminal (Linux fell over
when `x-terminal-emulator` was missing; macOS had none, now Terminal through `osascript`), and a josh install test
that assumed the host was not x86_64 Linux. Left: a BSD build is treated as Linux by `Platform::current` (no asset
exists for it, so updates say "no download"); the macOS self-update replaces the bare binary (inside an `.app`
bundle that would break a signature, but nothing is bundled or signed yet); josh publishes no Linux asset.

What diverged from the plan, for the next agent:
- **Phases 1-3 share one branch and PR** (`phase/1-skeleton`), not one each: they were built in one sitting and
  reviewed together. Phase 4 starts a new branch from it.
- **Toolchain installed on the maintainer's machine** (2026-12-14): rustup (stable 1.100.1, MSVC) via winget, and
  VS 2022 Build Tools with the VC tools workload. `cargo` lives in `~/.cargo/bin` (not yet on PATH in Git Bash:
  `export PATH="$HOME/.cargo/bin:$PATH"`).
- **The graph walks `--branches --remotes --tags HEAD`, not `--all`**: `--all` also walked private refs such as
  T3 Code's `refs/t3/...` checkpoints, filling the graph with unrelated commits. HEAD is dropped and retried when
  unborn (`Repo::log_page`); revisions end with `--` so a file named `HEAD` is never a revision.
- **Commit-graph suggestion**: measured 2026-12-14 on a generated 100k-commit repo with merges: a 1,000-commit page
  takes ~0.65 s without a commit-graph file and ~0.13 s with one. Above 400 ms with no file, the graph shows a
  banner offering `git commit-graph write --reachable` (copy button); the app never runs it.
- **Added at the maintainer's request mid-phase**: a scrollbar on the graph (`ScrollableElement::vertical_scrollbar`)
  and browser-style middle-click autoscroll (`src/ui/autoscroll.rs`: middle-click drops an anchor, distance sets
  speed, middle-click / any click / Escape stops).
- **Lane layout rule**: when a commit's first parent is already awaited in a lane to the right, that lane is pulled
  into the commit's column, so the line that started first keeps the lower lane (`graph::Layout::row`).
- **Tests and temp repos**: the maintainer's home folder is itself a git repo, so a temp dir is "inside a repo".
  Tests that need "not a repo" set `GIT_CEILING_DIRECTORIES` through `Runner::env`.
- **Proof run**: fmt, clippy `-D warnings`, 26 tests green; the app run on this repo and on the 100k repo, checked
  by screenshot: graph and labels match `git log --graph`, watcher picks up a new and a deleted file within 2 s,
  autoscroll and scrollbar work, the banner shows. Screenshots and test input go to the window by `PrintWindow`
  and posted window messages, never the real mouse. **Not yet run**: CI on macOS/Linux (no PR pushed), and
  smooth scrolling feel across 100k rows by hand.

Phase 4, what landed and what diverged:
- Diffs use `gpui_kit::component::diff` (`DiffState`, `Diff`, `DiffFile::parse`) fed with patch text from
  `Repo::patch(&PatchSource)`; syntax colours come from the `syntect` feature of `gpui-kit`. The diff replaces the
  graph in the centre (header: path, Unified / Split, Close); selecting another row closes it.
- Commit files: `git diff-tree --name-status -z -M --root -m --first-parent` (`git::diff`); untracked files diff
  through `git diff --no-index -- /dev/null <path>`, which exits 1, accepted via `Runner::run_accepting`.
- **Author pictures (maintainer's request, 2026-12-14)**: `src/avatar/`. Order: GitHub noreply address, then
  `gh api repos/<o>/<r>/commits/<sha>` for the author's `avatar_url` (GitHub origins only), then Gravatar with
  `d=404`; initials on a name-picked colour otherwise. Cached in the OS cache dir; misses remembered 7 days;
  `no_avatars = true` turns it off. This changed the "no network of our own" rule in `AGENTS.md` (pictures only).
- Path / Tree toggle for every file list (`app::file_tree`), and a right-click menu on commit rows with the copy
  actions; the write actions in that menu land with phases 6-7.
- Verified by screenshots: pictures fetched through `gh` on this repo, commit file list, diff with highlighting in
  both modes, tree view, context menu. 38 tests.

Phase 5, what landed and what diverged:
- `src/git/ops.rs`: typed writes on `Repo` (`stage`, `stage_all`, `unstage` via `git reset -q --` so it also
  works before the first commit, `unstage_all`, `discard`, `apply`, `commit` through `git commit -F <tempfile>`,
  `push` with `-u <origin or first remote> HEAD` when there is no upstream, `add_to_gitignore`), all `Mode::User`;
  `has_conflict_markers` and `ignore_choices` are pure. Discard from the staged list restores both sides from
  HEAD (`restore --staged --worktree --source=HEAD`, the rename's old path included); from the unstaged list only
  the working tree goes back to the index.
- `src/git/patch.rs`: our own unified-diff parser and patch builder. `DiffFile` in gpui-kit does not expose its
  hunks, so the patch text is parsed again here. Refused selections: none selected, a partial change in a hunk
  touching `\ No newline at end of file`, part of a creation undone (reverse on `new file mode`), part of a
  deletion done (forward on `deleted file mode`).
- UI in `src/ui/workspace/staging.rs` (a child module of `workspace`, sharing the struct). Hunk and line buttons
  sit in a bar above the diff rather than in its gutter. **Trap**: the diff component clears its line selection
  on any click anywhere (its text-selection `Cleared` event), including the press on our button, so the
  workspace keeps its own copy (`line_selection`) from `DiffEvent`s and ignores a clear while the pointer is over
  the bar. Inside the message inputs Ctrl+Enter is consumed by the input and arrives as
  `InputEvent::PressEnter { secondary: true }`; the window binding covers the rest.
- Tests fence git from the user's config with `testutil::user_repo` (no system/global config, fixed identity);
  the hook test uses `core.hooksPath` outside `.git`. 53 tests.
- Verified by screenshots on a throwaway repo: dark theme, hover Stage and Unstage, conflict-marker warning,
  stage a hunk, stage one selected line (the removed line kept as context), discard a hunk and a file through the
  confirm dialog, commit, amend with the prefilled message, the top graph row showing the typed summary and
  counts, the file menu. **Not run**: Ctrl+Enter by real keyboard (posted messages cannot hold Ctrl), Commit and
  push against a real remote from the UI (covered by a temp-repo test with a bare remote), light theme by eye,
  Open file / Show in folder.

- **Agent conventions set up** (2026-12-14, non-web Rust desktop): `AGENTS.md` is now the index, full
  rules in `rulebook/`, skills in `.claude/skills/rustygit-*`, `GLOSSARY.md`, `decisions/`, `issues/`,
  `.claude/settings.json` (auto memory off, no hooks yet: open question `decisions/standard-adoption.md` D1),
  `.gitattributes`/`.editorconfig` (LF) and a PR template into `main`. Read the map in `AGENTS.md` before phase 6.

Phase 6, what landed and what diverged:
- `src/git/branch_ops.rs`: checkout (a remote branch becomes a local tracking branch, or switches to the local
  one of the same name), detached checkout, create (at HEAD or a commit, optionally switching), rename, delete
  (`-d`; `is_unmerged_error` lets the UI ask a second time before `-D`), delete on a remote, set upstream,
  lightweight and annotated tags (message through `-F <file>`), push tag, `fetch --all --prune`, pull in three
  modes (`PullMode`, remembered as `pull_mode` in settings; `is_diverged_error` gives a plain-words message for
  ff-only), push (`push_branch`, force only as `--force-with-lease`) and clone. Names are checked with
  `git check-ref-format` before use. `Repo::push` from phase 5 is replaced by `push_branch`.
- `Runner::run_streaming` + `runner::Progress`: long commands keep git's last `--progress` line (split on `\r`
  and `\n`) for the banner, and Cancel kills the child (`GitError::Cancelled`). Logged like any command. Hook
  output (pre-push) arrives on the same stderr, so it shows in the banner while running and in the error banner
  when a hook fails.
- Ahead/behind and "gone" come from `for-each-ref %(upstream:track,nobracket)` (`refs::parse_track`, fixture
  tests); remote branches are grouped by `git remote` names (`refs::split_remote`, longest match, so a remote
  named `up/stream` works).
- UI in `src/ui/workspace/branches.rs` (child module like `staging.rs`): left panel (Local with ahead/behind,
  Remote per remote, Tags) with right-click menus and double-click checkout; toolbar Fetch, Pull (dropdown with
  the three modes, the remembered one checked), Push (dropdown with "Force push (with lease)…", confirmed),
  Branch, Clone…; commit menu gains create branch/tag/annotated tag here and confirmed detached checkout. Text
  input goes through `Workspace::prompt` (an alert dialog with inputs). Writes go through `run_write`, network
  commands through `run_long` (progress banner + Cancel); `run_write_with` hands a value to the success
  callback (the unmerged-delete second confirm). Errors now show in one banner above the panes (git's own
  stderr, with Dismiss) instead of only above the commit box.
- Background fetch: `fetch_interval_minutes` in settings, default 0 (off); `Mode::Background`, skipped while a
  user command runs, then a refresh.
- **Added mid-phase at the maintainer's request (2026-12-14)**: familiar ref labels (one per commit with "+N",
  hover expands in place, click / double-click / right-click on each ref), sync icons (laptop for local, the
  remote's picture or initial, tag icon, crossed cloud for a tag the remote lacks from `git ls-remote --tags`
  after a fetch), remote pictures (GitHub owner's `github.com/<owner>.png` through the avatar cache), and a
  no-overflow rule (`ui::labels::clip` everywhere, with tooltips). The app now serves gpui-kit's full icon
  catalog (`AllAssets`), since the default bundle lacks laptop, cloud and tag icons; it makes the binary larger
  (the catalog is about 2.8 MB of SVG).
- 65 tests (12 new: parsers incl. track and ls-remote tags, ref-label ordering and in-sync merging, remote URL
  and owner parsing, streaming, and branch/tag/remote ops in temp repos with a bare remote).
- Ref labels verified by screenshot (`s6_20`-`s6_26`): collapsed with "+2", hover-expanded over the next rows and
  collapsed on leaving, a pushed in-sync label (laptop + origin) against an unpushed `main ↑1`, a local-only tag
  `v2.0` beside `v1` on origin, the rust-lang owner picture on an origin pointed at GitHub, and a long branch name
  and long message ending in "…" at 1000 px wide. At 900 px the sha column is cut at the pane edge rather than
  hidden; columns that hide themselves when narrow are phase 13 work.
- Verified in the running app on a throwaway repo (screenshots in the session scratchpad `s6_*.png`):
  double-click checkout, branch menu, unmerged delete asking twice, Branch prompt then Push setting
  `-u origin`, ff-only pull on a diverged branch showing the plain-words error with ↑1 ↓1, Pull → Rebase,
  force-push confirm, annotated tag from the commit menu (`git cat-file -p` checked), Fetch picking up a new
  remote branch, double-click creating a tracking branch, Push tag, Clone… with live progress ("Receiving
  objects: 3% (3002/100051)") then opening the clone. Each checked with git in a terminal.
- **Not done / not verified**: Cancel pressed in the app (the clone finished first; cancel is covered by a unit
  test only, and on Windows it kills `git` itself, not helpers it spawned such as `git-remote-https`, which then
  exit on the broken pipe); background fetch by eye (off by default); light theme; edit remote URLs, prune
  merged branches, compare two branches and a separate incoming-commits badge (the toolbar's ↑/↓ shows it):
  carried to phase 7 or 11. Clearing a text field cannot be done by posted messages (no Ctrl+A), so the Clone
  folder was edited with posted Delete keys.

Phase 7 and 7b, what landed and what diverged:
- **Agent app runs never touch real settings** (first commit of the phase, after phase 6 testing put scratch
  repos into the maintainer's recent list): `RUSTYGIT_CONFIG_DIR` and `RUSTYGIT_CACHE_DIR`, read once at start
  (`app::settings::{config_dir, cache_dir}`); rule in `rulebook/project-and-stack.md`.
- `src/git/history.rs`: reset (`ResetMode` soft / mixed / hard), revert (a merge against parent 1), cherry-pick,
  reword the latest commit (`commit --amend --only -F`, staged work stays out), drop a commit (`rebase
  --autostash --onto id^ id`, refused with a plain reason for the root, a merge, merges after it, or a commit not
  on the branch), merge and rebase onto a branch, the in-progress operation (`in_progress_from` over
  `--git-path` markers) with continue / skip / abort, save a commit as a patch (`format-patch --stdout`), preview
  (`apply --numstat -z` + `--check`) and apply a patch file (mailbox: `am --3way`; plain diff: `apply --3way`),
  compare a commit with the working tree (`PatchSource::Compare`), GitHub commit and branch links. Commands that
  would open an editor get `GIT_EDITOR=true`.
- `src/git/reflog.rs`: Undo / Redo from HEAD's reflog. `plan` (pure) maps the newest action to `Soft` (commit,
  amend), `Keep` (merge, cherry-pick, revert, pull, rebase back to its `(start)`, am), `Restore` (a reset:
  `--mixed` when the files already match the old commit, else `--keep`) or `Checkout` (back to the branch we came
  from), stepping over no-op `reset: moving to HEAD` entries and the app's own `rustygit undo` entries
  (`GIT_REFLOG_ACTION`). Never undoes a push (`undo_unpushes`); no undo discards work, so none asks. Redo is kept
  in memory on `RepoState::redo` and only offered while HEAD is where the undo left it. Branch create / delete are
  not in HEAD's reflog and are not undone (they are one click to reverse by hand).
- `src/git/stash.rs`: list (`stash list` with a separator format), push (message, untracked), apply, pop, drop.
  Each stash is a node in the graph beside its base: the stash commits are extra tips of the graph walk
  (`Repo::graph_page`), their bookkeeping commits hidden (`log::hide_stash_internals`), paging counted by what git
  listed (`RepoState::listed`). `RefKind::Stash` / `LabelKind::Stash` label them; a stash row's right-click is the
  stash menu. A stash's diff is the stash commit against its base (tracked files; its untracked files are not
  shown yet).
- **7b, hooks**: `src/git/hooks.rs` lists hooks read-only (HOOKS section in the left panel; `--git-path hooks`
  follows `core.hooksPath`). Commit now runs streamed (`commit_streamed`) through `run_long`, so pre-commit and
  commit-msg output shows in the progress banner; push already streamed. A failed commit or push with hooks that
  could have stopped it shows a banner naming them ("stopped by a hook (pre-commit, commit-msg)") with the full
  output, Retry, and "Skip hooks and retry" (confirmed, commit and push only). Git does not say which hook failed,
  so for a commit the banner names the commit hooks installed, not the one that exited non-zero.
- UI in `src/ui/workspace/history.rs`; the commit menu gains Reset current branch to here (submenu: soft, mixed,
  hard confirmed with what is lost), Revert, Cherry-pick, Edit commit message (latest commit; warns when pushed),
  Drop commit (confirmed), Compare with working directory, Save as patch file, Apply patch from file (preview
  first), Copy link to commit on GitHub. Branch menus gain Merge into current branch, Rebase current branch onto
  this, Copy link to branch on GitHub. Toolbar: Undo / Redo (tooltip says what they would do; Ctrl+Z, Ctrl+Y,
  Ctrl+Shift+Z outside text inputs), Stash (click: all changes with new files; menu: tracked only, with message,
  apply patch) and Pop. `run_write_full` / `run_long_full` take an error handler; `confirm_as` gives a non-danger
  OK for previews; `op_notice` shows a success line (patch saved).
- **Diverged / left for later**: editing an older commit's message is disabled with its reason ("latest commit
  only, for now"): it needs phase 8's reword machinery. Squash a range, move a commit up or down, and
  cherry-picking several commits at once (the graph has no multi-select yet) go to phase 8. Take files from
  another branch goes to phase 11 (browse the tree at a commit). Hook banners for pull (pre-merge-commit,
  post-merge) and checkout (post-checkout) are not added: those hooks cannot stop the operation except
  pre-merge-commit, which shows as a plain error.
- Tests: 82 (16 new: reset modes, revert incl. a merge and a conflicting revert continued, cherry-pick of two and a
  conflicting one aborted, reword keeping staged work out, drop and its blockers, patch round trip as a commit
  and as a plain diff, compare, reflog parse and plans, undo and redo of commit / amend / checkout / hard and
  mixed reset in a temp repo, never undoing a push, stash list parse, stash with untracked, apply, pop, pop
  conflict keeping the stash, the stash node in the graph, hooks list, pre-commit / commit-msg pass, fail and skip
  with output captured, pre-push fail and skip).
- **Not verified in the running app** (2026-12-14): the maintainer's Windows session was disconnected
  (`query user`: Disc; LogonUI running), so GPUI rendered nothing and every screenshot was black
  (`s7_00.png`, `s7_01.png` in the session scratchpad). The app was launched with the scratch config folders and
  wrote only there. Every action above still owes its run-and-look check on a throwaway repo.

Phase 8, what landed and what diverged:
- `src/git/rebase.rs`: the todo built in full by pure functions (`build` from `TodoItem`s, `render`,
  `parse_todo` reading it back, `group_message` / `join_messages` for squash messages), `Repo::rebase_range`
  (the commits after a `Base::{Commit, Root, Onto}`, refusing a base off the branch, merges in range, or nothing to
  do; says whether any is pushed) and `Repo::interactive_rebase`, which checks the branch still matches the list,
  writes the todo and message files to a temp folder and runs `git rebase -i [--autostash] <base>|--root` with
  `GIT_SEQUENCE_EDITOR='<exe>' --sequence-editor '<todo>'` (paths through `sh_path`). `main` calls
  `rebase::helper_main` before anything else, so the binary is its own sequence editor. `rebase::shortcuts`
  plans reword-one, move-one and squash-a-run.
- **Diverged from the phase text**: squash is written as `fixup` plus the same `exec ... --amend -F` line as a
  reword, so there is no `--accept-editor` helper mode and no editor of any kind runs during a rebase (tests set
  `GIT_EDITOR=false`); continue after a conflict still runs with `GIT_EDITOR=true` as before. The amend uses
  `--no-verify` (git's own picks do not run pre-commit either) and `--allow-empty`. No `--rebase-merges`: a range
  with merges is refused with a plain reason. "Interactive rebase from here" starts after the clicked commit (it
  is the base, not rewritten).
- UI in `src/ui/workspace/rebase.rs`: the editor replaces the graph (newest at the top; action dropdown per row
  with a tooltip saying what it does; drag a row, the ↑ ↓ buttons, or Alt+Up / Alt+Down; P R E S F D; Ctrl+Enter
  starts, Escape cancels; a message box for a reword or a squash group, prefilled with the joined messages).
  Start asks first when commits are pushed (danger) or the tree is dirty (stash and put back). Stops are handled
  by the existing banner, which now says "stopped here so you can change this commit" for an `edit` stop.
  Entry points: commit menu "Interactive rebase from here…", "Edit commit message…" (any commit now; older ones
  through the rebase), "Move commit up" / "Move commit down"; branch menus "Rebase current branch onto this
  interactively…"; Ctrl+click / Shift+click marks graph rows, and the menu on a marked row offers "Cherry-pick
  selected commits (N)" (oldest first) and "Squash selected commits into one…" (must be next to each other).
- Tests: 94 (11 new in `git::rebase`, 1 integration test running the binary as the helper): todo build, render
  and read-back with a quoted path; git's own todo parsed; squash message joining and refusals; shortcuts; the
  log parser; reorder + reword + squash, fixup and drop, all-dropped refused; reword of an older commit then the
  whole rebase undone in one step; move down; root reword with a squash; `edit` stop then continue; a conflict
  aborted back to the original HEAD and resolved and continued; merges, a base off the branch and nothing to do
  refused; onto another branch; autostash. All in a repo folder with spaces, with the binary copied to a folder
  with spaces and a quote, `GIT_EDITOR=false`.
- **Owed visual checks** (2026-12-14: the Windows session is disconnected, `query user` shows Disc, and
  `PrintWindow` gives a black frame, `p8/s8_00.png` in the session scratchpad; the app was run with scratch
  `RUSTYGIT_CONFIG_DIR` / `RUSTYGIT_CACHE_DIR` and nothing was written to the real settings). Each needs running
  on a throwaway repo and the result confirmed with `git log`:
  - phase 7: every commit-menu action (reset soft / mixed / hard, revert, cherry-pick, edit message, drop, compare,
    save / apply patch, copy GitHub link); the Undo / Redo tooltips; the stash panel and the stash node in the
    graph; the failed-hook banner (Retry, Skip hooks and retry); the paused-operation banner.
  - phase 8: the rebase editor at a narrow and a wide window (rows clip, buttons stay visible) in both themes;
    dragging a row; Alt+Up / Alt+Down and P R E S F D with the list focused, and typing those letters in the
    message box not changing actions; Start with a pushed commit and with a dirty tree (the confirm wording); an
    `edit` stop and a conflict in the banner, Continue / Skip / Abort; "Edit commit message…" on an older commit;
    Move up / down; Ctrl+click and Shift+click marking, then cherry-pick and squash of the marked rows; undo of a
    whole interactive rebase from the toolbar.
  - A release build (Windows GUI subsystem) as the sequence editor: only debug builds were run by git here.
  - phase 9: on a throwaway repo, a merge, a rebase, a cherry-pick and a stash pop each stopped on conflicts:
    the "N files need you" banner and Resolve; the conflicted list first with Resolve on hover and its menu; the
    editor at a narrow and a wide window in both themes (names on the panes clip, buttons wrap, conflict rows
    coloured); Next / Previous moving all three panes; each Take button and a hand edit, then Save, checked with
    `git diff` / `git ls-files -u`; Save with markers left (the question); a CRLF file and a file with a diff3
    base; the cards for deleted-by-us / -them, binary, rename/rename and a submodule; "Put back in conflict…";
    Continue after the last file; "Open in merge tool" with a GUI tool configured.
  - phase 10 (2026-12-14: still Disc, first screenshot black, `p10/s10_00.png` in the session scratchpad), on a
    throwaway repo whose origin is a public GitHub repo, read-only: the PULL REQUESTS section with Mine / To
    review / All, check and review glyphs, Draft, rows clipping at the panel edge; ISSUES opening the browser;
    `#n` badges on branch labels in the graph and their click; the pull request view at a narrow and a wide
    window in both themes (header clips, action buttons wrap, description, reviewers with pictures, checks
    opening their links, commits, files, "Get the commits" then a file's diff); the toolbar Checks button and
    its menu; the banners for gh missing (point `gh_path` in the scratch settings at a missing file), not
    signed in (a scratch `GH_CONFIG_DIR`), and a remote that is not GitHub; the "Start a pull request…" dialog
    (prefill, base, draft, issues) opened and cancelled. Actions that change GitHub (create, merge, ready /
    draft, comment, approve, request changes, re-run) are checked only against the fake gh in tests, never a
    real repository.
  - phase 11 (2026-12-14: still Disc, `p11/s11_00.png` black), on a throwaway repo and on `scratchpad/big`:
    Ctrl+F opens the bar with the caret in it; Enter / F3 / Shift+F3 move through matches with the graph
    scrolling to each and the tint visible in both themes; each field (message, author, id, changes, changed
    lines, file) and Aa / .*; "n of N+" and No matches; Escape and × close; typing a new search while one runs on
    the big repo (the old one cancelled, the window responsive); the bar clipping at a narrow window. Filter menu:
    author and dates prompts (a bad date's message), the chips and their ×, the flat list note; Show only / Also
    show / Hide this branch from the left panel and from a graph label, and Show everything. File history from a
    commit's file and a working-tree file (a renamed file lists its old name, a click shows the diff below, a
    double-click jumps to the graph). Blame (age bar, pictures, `^` boundary, tooltip, click jumps, Ignore
    whitespace, a CRLF file, a repo with `.git-blame-ignore-revs`, Copy link to this line). Compare: two marked
    commits, a branch with the current branch, Compare with… with a bad name; files, diffs, both commit lists,
    Swap. Checkout file from here on a clean and a changed file (the confirm). The detail pane's message with an
    address, an id and `#n` clicked; a pull request's commit clicked.
  - phase 12 (2026-12-14: still Disc, `p12/s12_00.png` black), on throwaway repos: the WORKTREES section (path,
    branch, ✎ count, lock and prunable marks, tooltips, rows clipping), double-click and "Switch to this
    worktree" (the graph, WIP row and status follow; history / blame closed); the folder mark on a branch held
    elsewhere in the left panel and on its graph label; double-click on such a branch (the "Switch there"
    dialog); "Create worktree from here…" from a branch (existing branch, and one already checked out asking
    for a new name) and from a commit, the folder picker then the dialog, opening after; Lock… / Unlock;
    Remove… on a clean and a dirty worktree (both confirms); Prune after deleting a folder. SUBMODULES: the
    states (○ not set up, ↕ out of date, ✎ dirty), Update / Update all with progress, double-click opening it
    as its own repo; a submodule's diff in the working tree and in a commit showing the commit summary above
    the pointer lines. LFS: the banner with git-lfs missing and not set up ("Set up LFS for this
    repository"); Track this file / all files of this type / Stop tracking from an unstaged file's menu,
    `.gitattributes` staged; the LFS badge in commit and working-tree lists; an LFS image's diff showing sizes
    and the picture, not pointer text, in both themes; Repository settings (storage, Download LFS files with
    progress, Prune with its confirm, Read locks with a server that has none or errors). A bare repository:
    the banner, Pull / Stash / Pop disabled, the right pane's reason.
  - phase 13 and 13b (2026-12-14: still Disc, `p13/s13_00.png` black; the release build was launched with
    scratch `RUSTYGIT_CONFIG_DIR` / `RUSTYGIT_CACHE_DIR` on a throwaway repo, stayed up, wrote
    `session.toml` with the window's bounds and tab, and a second start with no folder restored it): the tab
    bar (titles clipping, ×, +, middle-click close, drag to reorder, the tab menu with Close other tabs, Move tab
    to new window and Move tab to window: X); Ctrl+T / Ctrl+W / Ctrl+Tab / Ctrl+Shift+Tab; the welcome screen's
    Pinned and Recent lists with Pin / Unpin and the open-here / new tab / new window menu; the repository
    switcher (click the repository name in the toolbar, or Ctrl+Shift+O); opening an already-open repository
    bringing its tab or window forward; Ctrl+Shift+N; a worktree's "Open in new window"; two windows on one
    repository updating together after a commit in either (and after a change in a terminal); closing one of
    two windows then quitting and restarting (only the remaining window comes back); position and size
    restored; the command palette (Ctrl+Shift+P and Ctrl+P: typing, arrow keys, Enter running the command,
    Escape) and its key hints; the shortcut sheet (F1, Ctrl+/, Escape); Alt+Left / Alt+Right after selecting
    several commits; Ctrl+1 / 2 / 3 moving between graph, files and diff, Up / Down / J / K in the file list
    opening each file, Escape closing the diff; the settings page (each switch, Save with a bad fetch number,
    git and gh paths, fonts, size − / + / Reset and Ctrl+= / Ctrl+- / Ctrl+0, the default pull request base in
    "Start a pull request…", private refs appearing in the graph) in both themes and "Follow the system"
    while the OS changes between light and dark; the diff header's Find (Ctrl+F in the diff, Enter /
    Shift+Enter, the match tint in both themes), Words / Letters / Lines, Whole file / Changes only (the hunk
    bar hidden in whole-file mode); an image's Before / After in a commit, unstaged, staged and new file; the
    Filter menu's First parent only and Merge commits only (chips, the flat-list note); the search bar's W
    (whole words) on message and author; "Browse files at this commit" and a file opened from it; a narrow
    window (tab bar, diff header buttons, settings rows clipping).
  - phases 10c and 11c (2026-12-15: screenshots still black, the app was not run): the PULL REQUESTS
    filter buttons Assigned to you / Review requested from you / All (labels clipping in a narrow left panel,
    the selected one marked, the choice back after reopening the repository, the palette's three "Pull
    requests: ..." commands); "Pin to left" / "Unpin" on a local and a remote branch's menu, the pinned line in
    the leftmost lane after scrolling past the first page, another tab of the same repository following, and
    the pin back after a restart.
  - phase 12b (2026-12-15: screenshots black, not looked at; the debug build was started with scratch
    `RUSTYGIT_CONFIG_DIR` / `RUSTYGIT_CACHE_DIR` / `RUSTYGIT_DATA_DIR` on a throwaway repo with josh in the
    scratch tools folder and stayed up): the folder menu on a Tree-view folder row (three items; greyed out with
    "Install josh" when josh is missing, and its notice); "Open folder as its own repo" opening a new tab with the
    view banner (clipping on a narrow window), a commit there, then "Write back → branch" and the repository's
    graph showing it; "Update from repo" after a commit in the repository; the FOLDER VIEWS section of the
    repository settings page (program path and version, combined view prompt, split prompt, the views list and
    Open, "Clear josh data" and its confirm) in both themes.
  - phase 13c (2026-12-15: the app was not run): the toolbar's Updates button and its dot when an update waits;
    the Updates page (four rows, Installed / Latest columns clipping on a narrow window, "gh is needed to update"
    with gh missing and signed out, "No release has been published yet" for RustyGit, Check now / Checking…);
    each confirm (Update and restart, Install josh, Run with the exact command) in both themes; "Install josh"
    from the folder menu opening the page and the confirm, then the folder items turning on; the settings page's
    "Check for updates daily" toggle; the palette's "Updates" command.
  - phase 13d (2026-12-15: the app was not run; screenshots come out black): Repository settings, SIGN-IN FOR
    THIS REPOSITORY with one account (only "Use a different sign-in for this repository"), then with two
    (the picker, the confirm, the GitHub panel reading again as the chosen account); "Add another GitHub
    account" opening a terminal with gh's browser flow, then Check again; "Choose saved login" and "Set
    identity" prompts and the local config they write; "Back to the usual sign-in" and its confirm; both themes;
    Tab reaching every button.
  - phase 13e (2026-12-15: the app was not run; screenshots come out black): with two accounts, the `@login ▾`
    button in the top bar, its list (accounts, "(this repository)", "Add another GitHub account"), a pick
    reading the GitHub panel again as that account; two tabs on different accounts showing their own; hidden
    with one account; "Switch GitHub account" in the palette; the settings toggle "Terminals follow the app's
    GitHub account" and `gh auth status` in a terminal changing on tab switch, and the "not signed in" notice;
    the Windows update confirm text, msiexec starting and the app quitting (needs a real release with an MSI);
    both themes; Tab reaching the button.

Phase 13e, what landed and what diverged:
- Switcher: `github::accounts::{shown_account, switcher_entries, show_switcher}`; the shared list is
  `AppState::gh_accounts` (`app_state::read_gh_accounts`, read at start and each time the switcher opens). The
  button sits in each tab's top bar (`Workspace::render_account_switcher`, `@login ▾`), hidden without a
  repository or with one account; its list is the palette (`PaletteKind::Accounts`, also "Switch GitHub account").
  Picking saves `RepoPrefs::gh_account` without a confirm (the repository settings picker keeps its confirm).
  No picture on the button yet (login text only).
- Terminal follow: `Settings::terminals_follow_account` (off by default), toggle on the settings page;
  `accounts::follow_plan` / `follow_terminals` read `gh auth status` in the user's own config and run `gh auth
  switch --hostname github.com --user <login>` only when that login is signed in there and not already active;
  otherwise a notice with the `gh auth login` step. Triggered by opening a repository, `Shell::activate` and a
  pick in the switcher. An account that lives only in an app folder can't be followed (by design).
- Author pictures' `gh api` lookups now run with the repository's account (`accounts::runner_in`). The update
  check stays on gh's active account: it is app-wide, not per repository.
- D14: `release::{rustygit_asset, pick_rustygit}` give `.msi` / `Packing::Installer` on Windows;
  `release::{msiexec_args, installer_launch}`; `updates::self_update` returns `SelfUpdate::{Swapped,
  Installer(path)}` and `updates::start_installer` runs it. The installer is left in `<data>/update-download`
  (msiexec reads it after the app quits; the next update replaces it). No relaunch: `msiexec` has none of its
  own, so the confirm tells the user to reopen; phase 14's MSI may add a "launch after install" action.
- Tests: 234 (8 new). msiexec, gh auth switch and the switcher were never run for real.

Phase 13d, what landed and what diverged:
- `github::accounts` (listing across folders, `gh-accounts/<n>` under the data folder, the login terminal:
  `cmd /c start` on Windows, `x-terminal-emulator -e` on Linux, the command shown to copy elsewhere);
  `Gh::with_config_dir`, `github::availability_in`; `git::credentials` (local config only);
  `RepoPrefs::gh_account`; UI in `ui/workspace/accounts.rs`.
- Per-repo commit identity did not exist before; added (`user.name` / `user.email`, local).
- Not covered: author-picture lookups (`gh api`) and updates still use gh's active account; a removed extra
  account's folder is not deleted from the app (gh auth logout with that folder is the way, by hand).
- gh keeps one credential-store entry per host and login, so the same login signed in in two folders shares it
  (from gh's source, not re-checked); the listing shows a login once, preferring the user's own folder.

Phase 13c, what landed and what diverged:
- `src/updates/` (no crate added: `sha2` was already a dependency; archives are unpacked by the system `tar`,
  `%SystemRoot%\System32\tar.exe` on Windows, through `Runner`). Latest versions come from `gh release view -R
  <repo> --json tagName,assets` for `Rix-Group/Git-eze` (then the old `Rix-Group/RustyGit`), `cli/cli`, `josh-project/josh` and (Windows only)
  `git-for-windows/git`; off Windows git's latest is shown as Unknown with the update command still offered.
  "release not found" is "No release has been published yet".
- **Asset naming for phase 14** (D14 A): `rustygit-<version>-<target>.zip` (Windows) / `.tar.gz` (macOS, Linux)
  holding `rustygit[.exe]` anywhere inside, plus `<asset>.sha256` (first word the hex). `<version>` is the tag
  without `v`; `<target>` the Rust triple. A release without a checksum (no `.sha256`, no GitHub digest) is refused.
- josh: the `.sha256` asset, else GitHub's `digest` (macOS's bare binary has no `.sha256` file); Linux and macOS
  x86_64 have no asset and get josh's install guide link. `josh::request_install` now installs; "Install josh" in
  the folder menu and repository page opens the Updates page and asks.
- Self-update: download into `<data>/update-download`, unpack, rename the running exe to `<exe>.old`, copy the new
  one in (put back on failure), relaunch with `std::process::Command` (the app itself, not git/gh/josh) and quit;
  `main` removes `<exe>.old` at start.
- git/gh: Windows `git update-git-for-windows -y` (through the configured git) and `winget upgrade --id GitHub.cli
  -e --accept-source-agreements --accept-package-agreements`; macOS `brew upgrade git|gh`; Linux shown only (`sudo
  apt install --only-upgrade ...`). Each shown in the confirm before it runs.
- Daily: `<data>/update-check.txt` holds the last check time; the startup check is skipped within a day or with
  `no_update_check = true` (also a toggle on the settings page). Its commands go to an app-wide `CommandLog`
  (`AppState::update_log`), not a window's log panel; checks from the page go to that window's log.
- Tests: 218 (16 new): version parse/compare, tags, release JSON (recorded josh r26.12.04), asset choice per
  platform, checksum files and digests, argv, FakeGh (now answering `release download` from prepared assets)
  download pass/mismatch/no-checksum, no release / missing / signed-out gh, josh install from a real `tar`-made
  archive into a temp tools folder, the binary swap and restore on a temp copy, update commands per OS, the daily
  stamp, row actions. Not run against a real release (none exist) and winget/brew/update-git-for-windows were never
  run.

Phase 12b, what landed and what diverged:
- `src/josh/` runs the separate `josh` program through `Runner` (no crate added): `locate` (app tools folder
  `<data>/tools`, then `PATH`), `args.rs` (every call `--no-distributed-cache`, clones `--no-forge`; the filter
  text `:/dir`, `:/"my dir"`, `:[::a/,::b/]`), views under `<data>/josh-views/<repo key>/<view key>/` with
  `staging.git` (the user's git `clone --bare --shared`), `work` (josh's filtered clone) and `view.txt`.
  **Diverged** from "josh adds objects and refs/josh/ to the user's repo": josh never runs in it (D13, rule in
  `rulebook/git-integration.md`). Folder history is the view's own graph (the same view as "Open folder as its own
  repo", reached from its own menu item). "Clear josh data" still deletes `refs/josh/` in the repository (left by
  josh run there by hand) through `git update-ref --stdin`, plus the app's views.
- New setting folder `app::settings::data_dir` (`RUSTYGIT_DATA_DIR`): views can hold commits not yet written back,
  so they are not in the cache.
- "Install josh" is a placeholder (`josh::request_install`, a notice naming the tools folder): phase 13c replaces
  it with `gh release download` into `josh::tools_dir()` after a confirm.
- Tests: 202 (10 new): argv, filters, versions; view folders and `view.txt` round trip with a fixture;
  `for-each-ref` and count parsers; `locate` order; a fake josh (`josh::fake::FakeJosh`) failing a clone, logged,
  the repository unchanged; clear deleting only `refs/josh/` and this repository's views; the folder list prompt
  parser; and the real round trip (`RUSTYGIT_TEST_JOSH`): open a view of `frontend/`, commit in it while the
  repository commits in `backend/`, write back (fast-forward of the checked-out branch, no `refs/josh/` left in the
  repository), update after a repository commit, a combined view, split into a new repository with no remote.
  Run with josh r26.12.04 (Windows x64 release asset, SHA-256 checked): passed. Without the variable it prints
  `SKIPPED: set RUSTYGIT_TEST_JOSH ...`; CI has no josh, so it is skipped there.

Phase 10, what landed and what diverged:
- `src/github/`: `args.rs` builds every `gh` argument vector (always `-R owner/repo`, so gh never asks which
  remote to use; user text as one argument, bodies through `--body-file`); `model.rs` holds the pure `--json`
  parsers (`parse_pr_list`, `parse_pr_view`, `parse_checks`, `parse_runs`, `parse_issues`, `parse_auth_login`,
  `parse_default_branch`) with fixtures recorded from gh 2.103 in `src/github/fixtures/`, and `CheckState` with
  `rollup` (fail beats pending beats pass); `text.rs` has the light Markdown for descriptions, the prefilled title
  and body, `Closes #n` linking and name lists; `mod.rs` has `Gh` (reads `Mode::Background`, actions
  `Mode::User`, `GH_PROMPT_DISABLED=1` and no update notice on every gh call), `availability` (not GitHub /
  gh missing / not signed in / ready, from `gh auth status --json hosts`, login only) and `problem` (rate limit,
  signed out, missing, other). `Runner`'s `Mode::Background` now also sets `GH_PROMPT_DISABLED=1`.
- `src/git/pulls.rs`: the commits a new pull request would hold (`messages_between`), `publish_branch` (`push -u`,
  streamed) for a branch with no upstream or unpushed commits, `has_commit`, `range_files` and
  `PatchSource::Range` (`base...head`) for a pull request's files, `fetch_pr_head` (`git fetch <remote>
  refs/pull/<n>/head`, only FETCH_HEAD; works for forks).
- `src/app/github_state.rs` (`RepoState::github`): lists, default branch, the checked-out commit's runs, when last
  read, rate-limit back-off (doubling from 90 s to 30 min, reset by a good read), `PrFilter`, `pr_for_branch`
  (forks never match a local branch).
- UI in `src/ui/workspace/github.rs`: PULL REQUESTS (Mine / To review / All, a ↻ button, "updated N min ago",
  the error or rate-limit line) and ISSUES (click opens the browser; menu copies the link or "Closes #n") at the
  bottom of the left panel, with a plain-words box and "Check again" / "Copy `gh auth login`" when gh is missing,
  signed out or the remote is not GitHub; `#n` + checks glyph badges in the graph's refs column; the pull request
  view in the centre (`PrView`, per window): title, author picture (the remote-picture path: github.com/<login>.png),
  base and head, review decision, actions (Check out, Open in browser, Merge… with method and delete-branch,
  Ready for review / Convert to draft, Comment…, Approve…, Request changes…), description, reviewers, labels,
  checks (click opens the link), commits, files (a diff per file once the commits are here, else "Get the
  commits"); "Start a pull request…" on local and remote branch menus (title / body from the commits, base =
  the repo's default branch, reviewers, labels, issues to close, draft; pushes the branch first when needed);
  the toolbar's Checks button for the checked-out commit (opens the first failing run; menu: view each run's
  logs, re-run failed jobs).
- Reads: once when a repo opens, after Fetch, from the ↻ button, and every 90 s from a 15 s timer that only acts
  while the window is the active one. A refresh from the file watcher never reads GitHub.
- **Diverged**: "To review" matches only requests to the signed-in user, not to their teams (gh's `--json` does
  not say who is in a team; see D8). "Open in browser" and check links use the OS browser (`cx.open_url`), not
  `gh ... --web`; no request is made by the app. The merge dialog marks the default method "merge commit" and does
  not remember the last choice. Clickable commit ids and URLs in commit messages and "copy a link to a file"
  (plan phase 10 list) are not built: moved to phase 11 with the commit detail work. The PR's commits are listed
  but not clickable.
- Tests: 136 (25 new): every parser on its fixture (empty output, drafts, no checks, failing and pending checks,
  a fork, team requests, signed-in / none / broken auth), every argv builder, availability through a fake `gh`
  (a `.cmd` / `sh` script on a temp path given to `Runner::program`, answering from fixture files and recording
  its arguments and `GH_PROMPT_DISABLED`), reads and actions through the fake (body files removed after),
  failure sorting (rate limit, signed out, other, missing), back-off and filters, Markdown-lite, prefill and issue
  linking, and in temp repos the commits between, range files and patch, and publishing to a bare remote. No test
  reaches GitHub.
- **Not verified in the running app**: the session is disconnected (first screenshot black). The exact read
  commands were run once by hand against a public repository (read-only) and parse. The debug build was launched
  with scratch `RUSTYGIT_CONFIG_DIR` / `RUSTYGIT_CACHE_DIR`; the real settings folder was not touched.

Phase 13 and 13b, what landed and what diverged:
- **Windows and tabs** (`src/ui/shell.rs`, `src/ui/app_state.rs`): each window's root view is a `Shell` holding
  its tabs (one `Workspace` each) over the active one. Tabs open (+, Ctrl+T), close (×, middle-click, Ctrl+W;
  the last becomes a welcome tab), reorder by drag, step (Ctrl+Tab / Ctrl+Shift+Tab), and have a menu: Close,
  Close other tabs, Move tab to new window, Move tab to window: X. New Window is Ctrl/Cmd+Shift+N. The
  `AppState` global holds the settings (shared by every window and saved write-then-rename), the open windows,
  and `app::hub::Hub`: which tabs show which repository, keyed by folder (case and slashes normalised). One
  file watcher per repository lives there; a change on disk refreshes every tab showing it, and a write in one
  tab (`Workspace::refresh_soon`) refreshes the others through `app_state::repo_changed`. Opening a repository
  that is already open (welcome screen, switcher, Open…, a worktree) brings that tab and window forward
  (`open_view`, `focus_view`); a tab restored or moved opens its folder regardless. "Open in new window" is
  on recent and pinned repositories and on worktrees (the phase 12 item is enabled).
- **Session** (`app::session`): `session.toml` beside the settings, every window's position, size, maximised
  state, tabs and active tab, written on every change; a window closing leaves it unless it is the last one,
  so the next start reopens it. Start-up opens the folder on the command line, else the session (setting
  `restore_session`, on by default), else a welcome window. Closing the last window quits on Windows and
  Linux and leaves the app running on macOS.
- **Command palette and switcher**: gpui-kit's `command::Command` with our own ranking (`app::palette`,
  initials and runs first, every typed letter in order); Ctrl+Shift+P and Ctrl+P list every command with its
  keys; the repository switcher (Ctrl+Shift+O, or a click on the repository name in the toolbar) lists open,
  pinned and recent repositories. **One table** (`ui::keymap::commands`) binds the keys, fills the palette
  and the shortcut sheet (F1, Ctrl+/); a test fails on a key bound twice in one context.
- **Keyboard**: Ctrl+1 / 2 / 3 move focus between graph, file list and diff (each has its own focus and key
  context: `Graph`, `Files`, `Diff`); Up / Down / J / K in the file list open the next file; Escape in the
  diff closes it; Alt+Left / Alt+Right go back and forward through selected commits (`app::nav::History`).
  Fetch, Pull, Push, New branch, Stash, Pop and the graph modes are palette commands without keys.
- **Settings page** (Ctrl+, or the toolbar's Settings, also from the welcome screen): git and gh paths, author
  pictures, theme (dark, light, follow the system), interface and code fonts, size (70-200 %, also Ctrl+= /
  Ctrl+- / Ctrl+0), pull mode, fetch interval, default pull request base (used by "Start a pull request…"),
  private refs in the graph, restore session. New settings fields are all defaulted: an old file loads (test).
- **Diffs**: Find in the diff (Ctrl+F while the diff has focus; matches tinted with `span_highlights`, Enter /
  Shift+Enter step, `app::find`); Words / Letters / Lines switch the component's own inline emphasis
  (`DiffInlineUnit`); Whole file asks git for a million lines of context and shows everything, Changes only
  goes back to git's three (the hunk bar is off in whole-file mode, since staging needs git's own hunks);
  images (by extension) show Before / After side by side, read with `cat-file` into the cache folder's
  `image-diff` (`tools::image_sides`, `load_image_side`).
- **Moved from phase 11**: First parent only and Merge commits only in the Filter menu (`Walk::first_parent`,
  `merges_only`; merges-only shows a flat list, first-parent keeps only the mainline parent so lanes close);
  `show_private_refs` walks `--exclude=refs/stash --all`; whole-word search (W, message and author) finds the
  text with git, then keeps commits where it stands as a word (`search::keep_whole_words`, since git's `-E`
  has no portable word boundary); "Browse files at this commit" lists the commit's tree (`ls-tree -r -z`) in
  place of the graph, each file shown whole (`PatchSource::Blob`).
- **Diverged**: (1) Each tab keeps its own `RepoState`; the watcher, the refresh signal and the settings are
  shared, not one `RepoState` per repository (see D11). (2) Dragging a tab out of a window is not built: GPUI
  delivers a drag's moves only to the window it started in, so "Move tab to new window" and "Move tab to
  window: X" stand in for drag-out and back. (3) No word-diff tokeniser of our own: gpui-kit's diff component
  already emphasises changed words (`DiffInlineUnit::Word`), so the switch drives that and its tests are the
  component's. (4) Collapse to changed lines is the component's context folding over a whole-file patch,
  tested through the argument builder (`args_with_context`). (5) macOS has no app menu yet, so with every
  window closed New Window needs the Dock; phase 14 adds the menu bar.
- Tests: 182 (19 new): settings from a pre-phase-13 file and a phase 1 file, round trip of every new field,
  scale bounds; session round trip of two windows and broken files made safe; hub (two spellings of one
  folder share one entry, both views hear a change, release); palette ranking; back / forward; keymap
  (no duplicate binding per context, distinct labels, key names); find and whole-word matching; walk modes and
  private refs argv; whole-word search parsing; `split_z`, whole-file patch parsed by the diff component, the
  context argument; image sides from each source and the bytes read from HEAD, index and work tree; browse
  (tree listing, a file as a patch); theme following the OS.
- **Not verified in the running app**: the Windows session is disconnected (`query user`: Disc) and the first
  screenshot was black (`p13/s13_00.png`), so phases 7-12 stay owed and phase 13's are added to "Owed visual
  checks". The release build ran with scratch config and cache folders on a throwaway repository and restored
  its session on a second start; the real settings folder was not touched (its timestamp checked).

Handover for phase 14 (release): the app starts in `ui::app_state::open_initial`; a macOS app menu
(`cx.set_menus` with New Window, Settings, Quit) and Dock reopen belong to packaging. Settings and the session
live in `RUSTYGIT_CONFIG_DIR` or the OS config dir; the image-diff and LFS previews in the cache dir. New
commands go in `ui::keymap::commands` only (keys, palette and sheet follow). D10 (folder views) and D11 (shared
repository state) are open.

Phase 12, what landed and what diverged:
- `src/git/worktree.rs`: `worktree list --porcelain -z` parser (path, HEAD, branch, bare, detached, locked with
  reason, prunable with reason), `held_elsewhere`, `same_path` (slashes and Windows case), `add_args` (an
  existing branch, or `-b <new> <path> <rev>`, with `--end-of-options`), `Repo::{worktrees,
  worktree_changes (status run in that folder, Background), add_worktree, remove_worktree (force), lock_worktree
  (reason), unlock_worktree, prune_worktrees}`, and `is_held_error` / `is_dirty_error` from git's `LC_ALL=C`
  stderr.
- `src/git/submodule.rs`: `submodule status` parser (the four flags; the describe part is cut only from an
  initialised line, so a path ending in `)` survives), `subproject_change` (the `Subproject commit` lines of any
  patch), `Repo::submodule_summary` (`log --left-right old...new` run inside the submodule; added, removed or
  unavailable said in words), `update_submodules` (`update --init --recursive --progress`, streamed).
  `status::Status::dirty_submodules` reads the porcelain v2 `sub` field (`S.M.` / `S..U`).
- `src/git/lfs.rs`: `.gitattributes` patterns with `filter=lfs`, file and extension patterns (spaces as
  `[[:space:]]`), pointer parsing, `pointer_change` on a patch, `ls-files --json` and `locks --verify --json`
  parsers, `is_locked_push_error`, sizes; `Repo::{lfs_version, uses_lfs, lfs_filter_ready (filter.lfs.process),
  lfs_install (--local), lfs_track / lfs_untrack (then `git add -- .gitattributes`), lfs_files, lfs_locks,
  lfs_lock, lfs_unlock (force), lfs_pull (streamed), lfs_prune, lfs_store (common git dir), lfs_content (`cat-file
  blob` then `git lfs smudge` with the pointer on stdin)}`. All through `Runner`.
- `Repo::open` asks `rev-parse --is-bare-repository --git-dir`; a bare repository has `Repo::bare`, its git
  folder as `root`, and an empty status (HEAD's branch from `symbolic-ref`).
- UI in `src/ui/workspace/worktrees.rs`: WORKTREES (only when there is more than the main one) and SUBMODULES
  sections; worktree menu (switch, show in folder, copy path, lock / unlock, remove, prune); "Create worktree
  from here…" on branch and commit menus (folder picker for the parent, then folder name and branch; opens
  after); a folder mark and tooltip on a branch checked out elsewhere, in the left panel and on graph labels
  (`Label::elsewhere`); checking out such a branch explains and offers "Switch there". Switching shows the
  other worktree in the same window through `Workspace::open` (which closes explore, search, a PR and the
  settings page), so its own WIP row and status come with it. The LFS banner (missing / not set up, with "Set
  up LFS for this repository"), LFS items in working-tree file menus, an LFS badge and lock mark in file lists, a
  submodule's commit summary above its diff, an LFS pointer diff replaced by sizes and (images) the real
  picture, written by content id under the cache folder's `lfs-preview`. "Repository settings" in the toolbar
  opens a page in place of the graph: LFS version, file count, local storage, Download LFS files, Prune
  (confirmed), locks (read on request: a network call), worktrees. A push stopped by someone else's lock gets
  a plain-words error instead of the hook banner (skipping hooks would skip the LFS upload).
- **Diverged**: "Open in new window" is shown disabled with "(comes with multiple windows)": phase 13b builds
  windows. LFS objects after Pull are fetched by `git lfs pull` in the same progress banner; on checkout the
  user's git runs LFS's own filter (no separate progress). Locks are read only on request and after a lock
  change, never on a timer. The bare-repository mode turns off Pull, Stash, Pop and the working-tree pane, and
  leaves other actions to git's own refusal in the error banner. Worktree status is read for at most 8 other
  worktrees per refresh.
- Tests: 163 (11 new): worktree porcelain fixture (detached, locked with and without reason, prunable, a path
  with a space, a bare entry); worktree add (existing and new branch), list, branch held elsewhere refused and
  recognised, per-worktree status, lock / unlock, dirty remove refused then forced (branch kept), prune; submodule
  status fixture, subproject lines and summary parsing, and in temp repos add / out of date / summary / update /
  a fresh clone not initialised then updated; status `sub` dirt; LFS attribute, pointer, patch and JSON fixtures
  (locks from a recorded fixture: no LFS server is used), and in a temp repo `lfs install --local`, track /
  untrack writing and staging `.gitattributes`, a committed pointer smudged back to the exact bytes, storage
  measured, prune; a bare repository opened. git-lfs 3.8.0 is installed on this machine, so the LFS temp-repo
  test ran; where it is missing it prints `SKIPPED: git-lfs is not installed` and passes.
- **Not verified in the running app** (2026-12-14): the Windows session is still disconnected (`query user`:
  Disc) and the first screenshot was black (`p12/s12_00.png`), so phases 7-11 stay owed and phase 12's are added
  to "Owed visual checks". The release build was launched with scratch `RUSTYGIT_CONFIG_DIR` /
  `RUSTYGIT_CACHE_DIR` on a repo with worktrees, LFS and a submodule, on the submodule and on a bare clone, and
  stayed up; the real settings folder was not touched.

Handover for phase 12b (folder views with josh): per-repo state is on `RepoState` (`worktrees`, `submodules`,
`lfs`); `Workspace::switch_to_worktree` is the way to show another folder of the same repository in the window,
and a filtered view can reuse it. `Repo::bare` marks a repository with no work tree. The repository settings
page (`worktrees::RepoPage`, `render_repo_page`) is where clearing `refs/josh/` belongs.

Phase 11, what landed and what diverged:
- `src/git/search.rs`: commit search over the graph's own walk and order (`git log <walk> --topo-order
  --format=%H` plus `--grep`, `--author` (both `--fixed-strings` or `--extended-regexp`, `--regexp-ignore-case`
  unless Match case), `-S` (`--pickaxe-regex` with .*), `-G`, or a pathspec (`:(icase)` unless Match case)); an id
  search lists the walk and keeps ids starting with the typed hex (`parse_ids`). Pages of 500 matches; each page
  runs through `Runner::run_streaming` so a newer search cancels the old process.
- `git::log::Walk` (on `RepoState::walk`): show only some refs (solo, "Also show this branch"), hide refs
  (`--exclude=<name>` before each of `--branches` / `--remotes` / `--tags`; HEAD is left out while anything is
  hidden so it cannot bring a hidden branch back), author (`--author` with the text escaped, any case) and a
  date range (`--since` / `--until`, whole days, `YYYY-MM-DD` checked by `log::is_day`). **Diverged**: with an
  author or date filter the rows' parent lines are dropped (`Repo::graph_page` clears parents) and the graph is a
  plain list, since git does not rewrite parents for those limits and lanes would never close. "Pin to left" is
  not built: see D9. **Not built, moved to phase 13**: first-parent and merges-only modes, the hidden-private-refs
  setting, browsing the tree at a commit, and whole-word search (git's `-E` has no portable word boundary).
- `src/git/file_history.rs`: `log --follow -M -z --name-status` on HEAD (at most 5,000), each commit with the file's
  name then (a merge with no entry keeps the name newer commits lead to). `src/git/blame.rs`: `blame
  --porcelain` parser (also reads `--line-porcelain`), boundary commits, the filename per commit (renames), CRLF
  `\r` dropped, `-w`, and `--ignore-revs-file=.git-blame-ignore-revs` when that file exists and
  `blame.ignoreRevsFile` is not set (git applies the setting itself). `src/git/compare.rs`: `diff -z -M
  --name-status a b`, `log a..b` both ways (newest 1,000 each), `rev-list --left-right --count`, `resolve_commit`
  (`rev-parse --verify --quiet --end-of-options <rev>^{commit}`), `commit_message` (`show -s --format=%B`), and
  `checkout_file` (`checkout <rev> -- <path>`, which also stages it, `Mode::User`). `PatchSource::Between` diffs
  one file between two revisions.
- `src/app/links.rs`: web addresses (trailing punctuation and unbalanced brackets dropped), commit ids (7-40 hex
  with a digit, word-bounded) and `#n` in messages; `history::github_file_url` (permalink at a commit, `#L<n>`)
  and `encode_path`, shared with `github_branch_url`.
- UI in `src/ui/workspace/explore.rs`: a bar over the graph (Search, Filter menu with author, dates and Show
  everything, a chip per filter with ×); the search bar (Ctrl+F, Enter and F3 next, Shift+F3 previous, Escape or
  × closes; field menu, Aa, .*, "n of N+"), matches tinted in the graph with a bar on the left and the current one
  stronger; `jump_to_commit` loads pages until the commit is there (`pending_jump`, resumed by `load_more`).
  Branch, remote and tag menus gain Show only / Also show / Hide this branch, Compare with current branch,
  Compare with…; the commit menu gains Compare with…, Compare with current branch, Compare the two selected
  commits (Ctrl+click two). Every file menu gains File history, Blame, Checkout file from here (commit lists;
  confirmed when the file has uncommitted changes) and Copy link to file on GitHub. File history, blame and
  compare replace the graph (`Explore`, per window) with the diff below the list. Blame rows: an age bar, the
  author picture, short id (`^` for a boundary), date, line number and text; the tooltip has the summary; a click
  jumps to the commit; the menu copies a line permalink. The detail pane shows the full message with clickable
  addresses, ids (jump) and `#n` (opens GitHub). A pull request's commits jump to the graph on click.
- Measured 2026-12-14 on `scratchpad/big` (100k commits, no commit-graph file), the exact argument vectors the app
  runs, git 2.56 on Windows: message search ~0.66 s for the first page (also with no match, a full walk), a
  later page (`--skip=500`) ~0.61 s, author ~1.0 s, `-S` ~1.2 s, `-G` ~2.3 s, path ~1.2 s, an id search (lists all
  100k ids) ~0.65 s. Each runs off the UI thread and is cancelled by the next. **Known cost**: a match deep in
  history is reached by loading graph pages of 1,000 (~0.65 s each without a commit-graph file), so the last of the 100 pages
  is reached after about a minute of paging in the background; the window stays usable. A later phase can seek the page
  directly (`--skip` computed from the match's position).
- Tests: 152 (16 new): walk args (solo, hide with remotes containing `/`, limits, escaping), day check, search argv per
  field and option, id prefix, id parsing, search in a temp repo for every field; blame porcelain fixture
  (repeats, boundary, CRLF, a tab in a line, renamed filename), broken output, argv, and in a temp repo a renamed
  CRLF file, `-w` and `.git-blame-ignore-revs`; file history fixture (rename, merge) and a temp repo following a
  rename with each commit's patch; compare counts parsing and two branches with slashes compared, a file's diff,
  revisions resolved, checkout file from a branch, the full message; link finding and GitHub links from https,
  scp-style and ssh remotes, branches with slashes, paths with spaces, `#` and non-ASCII.
- **Not verified in the running app** (2026-12-14): the Windows session is disconnected again (`query user`:
  Disc) and the first screenshot was black (`p11/s11_00.png` in the session scratchpad), so nothing was looked at;
  phases 7-10 stay owed and phase 11's are added to "Owed visual checks". The app was launched once with scratch
  `RUSTYGIT_CONFIG_DIR` / `RUSTYGIT_CACHE_DIR`; the real settings folder was not touched.

Handover for phase 12 (worktrees, submodules, LFS): graph contents now depend on `RepoState::walk`; a WORKTREES
section can reuse `explore::ref_explore_items` for its branch menus. Per-window view state added here
(`Workspace::search`, `explore`, `pending_jump`) stays on `Workspace`; the walk is per repo. `jump_to_commit` /
`jump_to_rev` are the way to show a commit from anywhere. Blame and file history read HEAD; a worktree switch
must close `Workspace::explore`.

Handover for phase 11 (history power): `PatchSource::Range` diffs any `base...head` and `Repo::range_files`
lists its files, which "compare any two revisions" can reuse. Clickable commit ids and URLs in messages, and
"copy a link to a file", were moved here from phase 10; the GitHub URL helpers are `history::github_commit_url`
/ `github_branch_url`, and `cx.open_url` opens a link. GitHub data lives on `RepoState::github`; a commit's pull
request can be found from `GithubState::prs` (`head_ref_oid`).

Phase 9, what landed and what diverged:
- `src/git/conflict.rs`: `parse_unmerged` (`git ls-files -u -z`, stages 1/2/3 per path), `classify` into
  `ConflictKind::{Text, Binary, DeletedByUs, DeletedByThem, AddedByUs, AddedByThem, BothDeleted, Submodule}`
  (binary = a NUL in the first 8000 bytes of either side, or a symlink), `parse_marker_size` (`check-attr -z
  conflict-marker-size`), and the marker parser `Doc::parse` working on bytes: plain text and `Hunk`s (ours,
  optional diff3 / zdiff3 base, theirs, labels, the raw bytes, the marker lines' ending). `render` gives the
  input back byte for byte; `resolve(ix, Choice)` swaps one hunk for ours, theirs or both (either order, a line
  break added in the file's ending when a side lacks one). A marker of another length, a marker inside a side, and
  an unclosed conflict are text. Hand edits go through `apply_edit`, which keeps the bytes of every line before and
  after the edited block (mixed endings survive) and writes edited lines with the file's usual ending; a file that
  is not UTF-8 is resolved by the buttons only. Writes: `save_resolution` (write the file, `git add` when no
  markers are left), `take_side` (`checkout --ours|--theirs` + add), `keep_file`, `delete_file` (`rm`),
  `take_submodule` (`update-index --cacheinfo 160000,<commit>,<path>`), `reopen_conflict` (`checkout -m`),
  `merge_tool` / `run_merge_tool` (`mergetool --tool=<merge.tool> --no-prompt -- <path>`).
- UI in `src/ui/workspace/conflicts.rs`: `ConflictEditor` (per window, on `Workspace`) replaces the graph. Ours
  and theirs side by side, each named (`side_names`: in a merge, cherry-pick or revert ours is the current branch
  and theirs the marker's label; in a rebase ours is "the branch you are rebasing onto" and theirs "your commit
  <label>"; after a stash pop theirs is "stashed changes"), the result below (gpui-kit `EditorState`, editable,
  conflict rows coloured by a `LineDecorationProvider`), a bar with "N conflicts left", Conflict i of n,
  Previous / Next (all three panes move), Take ours / Take theirs / Take both (ours first, theirs first), and a
  footer with "Save and mark resolved" (asks first if markers remain, then saves without marking), "Use our whole
  file", "Use their whole file". Other kinds get a card in plain words with their choices (keep / delete, pick a
  side, confirm deleted, pick a submodule commit). "Open in merge tool" appears only when `merge.tool` is set.
  After a resolution the next conflicted file opens by itself.
- The staging panel lists conflicted files first with a Resolve button on hover and a menu (Resolve, use either
  whole file, merge tool, Mark resolved); files resolved in the app are listed under "Resolved" with "Put back in
  conflict…" (confirmed) until the operation ends (`RepoState::resolved`). The paused-operation banner says "N
  files need you" with Resolve; when everything is resolved it says so and Continue is the next step. A stash pop
  with conflicts (no paused operation) gets its own banner with Resolve.
- **Diverged**: whole-file "take ours / theirs" uses git (`checkout --ours`), so it takes that side's whole file,
  dropping the other side's non-conflicting changes to it; the per-hunk buttons keep them. There is no in-editor
  "all hunks ours" button: the hunk buttons and the whole-file buttons cover it. `git checkout -m` labels the
  restored markers "ours" / "theirs" rather than the branch names; the panes keep the names worked out when the
  file was first opened.
- Tests: 111 (17 new): ls-files parser and classification, marker size, hunk parsing and exact round trip,
  ours / theirs / both in both orders with exact bytes, diff3 and zdiff3 bases, text that only looks like markers
  (longer markers, nested, unclosed, a custom marker size), CRLF kept and joined, hand edits on a mixed-ending
  file; in temp repos: a CRLF merge resolved by hunk and continued, a rebase resolved and continued, take a side
  then `checkout -m` brings the markers back, modify/delete in both directions (keep and delete), binary, a
  rename/rename, a submodule conflict, merge tool configured or not; side naming per operation.
- **Not verified in the running app** (2026-12-14): the Windows session is still disconnected (`query user`:
  Disc) and the first screenshot was black (`p9/s9_00.png` in the session scratchpad), so the phase 7 and 8 checks
  stay owed and phase 9's are added below. The release build was launched once with scratch
  `RUSTYGIT_CONFIG_DIR` / `RUSTYGIT_CACHE_DIR`; the real settings folder was not touched.

Handover for phase 10 (GitHub via `gh`, kept for reference): conflicts need nothing from phase 10. New per-repo state goes on
`RepoState` (as `resolved` and `merge_tool` did). `history::read_state` is where cheap per-refresh reads live; a
`gh` read belongs in its own background task so a slow `gh` never delays the status refresh. The centre pane
switches between the rebase editor, the conflict editor, a diff and the graph in `render_repo`; a pull-request
view would be one more branch there.

Handover for phase 9 (conflicts, kept for reference): a rebase or cherry-pick stopped on conflicts shows the paused-operation banner
(`render_history_banners`) with the count of conflicted files and Continue disabled until none are left; phase 9
adds the conflicted-file list and ours / theirs from it. `Repo::continue_op` keeps git's message (`GIT_EDITOR=true`),
which is what an interactive rebase needs too; the rebase's later `exec` amend lines read message files from the
temp folder `interactive_rebase` made, so nothing may clean temp folders while a rebase is paused.

Handover for phase 8 (interactive rebase): reword of an older commit, squash a range, move up / down and drop
from the list belong there; the commit menu's disabled "Edit commit message (latest commit only, for now)" item in
`history::commit_history_items` becomes the entry point. Reuse `Repo::in_progress`, `continue_op` / `skip_op` /
`abort_op` and the in-progress banner (`render_history_banners`), which already handle a paused rebase, and
`Repo::no_editor` for commands that must not open an editor. Undo already treats a whole rebase (`(start)` to
`(finish)`) as one action. Keep new per-repo state on `RepoState` (multi-window, 13b).

Handover for phase 7 (history operations, kept for reference): reuse `run_write` / `run_write_with` / `run_long`, `confirm` and
`prompt`; menu items that call a workspace method with an argument are built by `commit_action` (commit menu)
and the `item` closures in `branches.rs`. The checkout/create-here items of phase 7's list already exist.
**Do not bake in a single window**: multi-window (phase 13b) makes the app state per repo (keyed by path, one
watcher per repo) with views per window, so new state that belongs to the repo (refs, status, in-progress
operations) should live on `RepoState`, not on `Workspace`.

Handover for phase 6 (kept for reference): writes go through `Workspace::run_write` (background, then
`refresh_soon`, which queues a refresh if one is running) and confirmations through `Workspace::confirm`; reuse
both. Push in `Repo::push` has no progress or cancel yet: phase 6's streamed progress should replace it. The
sidebar is still plain text in `render_sidebar`.

Handover for phase 5 (staging, kept for reference): the working-tree lists are built in `Workspace::render_detail` from
`Status::staged()` / `unstaged()`; each row already knows its `PatchSource`. Hunk and line staging should build a
patch from the `DiffFile` the diff view holds (it exposes `selected_lines()`) and apply it with
`git apply --cached` through `Runner::run_with_input` in `Mode::User`.

Handover (kept from phase 3): diff text arrives via `git diff`/`git show` through `Runner` in `Mode::Background`;
`gpui-kit` has a `syntect` feature and a `component::diff` module worth reading before writing a diff view.
The detail pane is `Workspace::render_detail` in `src/ui/workspace.rs`.

## Review 2026-12-14

A critical read of this plan against the code it will call (git 2.56, gh 2.103 on the maintainer's machine)
found these, all now fixed in the sections named:

1. **Background reads would take `index.lock`.** A plain `git status` refreshes the index and can collide with
   the user's own `git` and retrigger the watcher in a loop. Fixed: `GIT_OPTIONAL_LOCKS=0` (`src/git/`).
2. **Reword through `GIT_EDITOR` could not work reliably**: git calls the editor once per reworded commit with
   nothing that says which commit. Fixed: `exec git commit --amend --file=...` after each `pick` (phase 8).
3. **`GIT_SEQUENCE_EDITOR` is run through `sh`**: an unquoted Windows exe path with spaces breaks. Fixed:
   quoting rule written into phase 8.
4. **Discard missed untracked and newly added files.** Fixed (`src/git/`).
5. **In-progress state by `.git/` path breaks in worktrees.** Fixed: `git rev-parse --git-path`.
6. **Test step used `gh auth logout`**, changing the real login. Fixed: a bad `gh` path in settings.
7. **No build toolchain on the machine** (no Rust, no MSVC build tools). Recorded under Orientation; installing
   them is the first step of phase 1 and the maintainer's to approve.
8. **`--topo-order` first-page cost** on large repos without a commit-graph. Fixed: measured in phase 3; the app
   suggests, never runs, `git commit-graph write`.
9. **Conflict phase named no mechanism.** Fixed (phase 9).

## Orientation

- The repo is empty apart from `README.md` (commit `a05db24`). No Rust code, no CI, no `AGENTS.md` yet.
- Build prerequisites, checked on the maintainer's Windows machine 2026-12-14: `git 2.56.0.windows.2` and
  `gh 2.103.3` (logged in) are present; **`cargo`/`rustc` are not installed, and no Visual Studio C++ build tools
  were found** (`vswhere.exe` absent). GPUI on Windows needs the MSVC Rust toolchain (`rustup`, target
  `x86_64-pc-windows-msvc`) and the VS Build Tools "Desktop development with C++" workload with a Windows SDK.
  macOS needs Xcode (Metal); Linux needs the Vulkan, X11/Wayland and xkbcommon dev packages listed in Zed's
  Linux build docs.
- Machine formats to rely on (stable, documented in `git help`): `git status --porcelain=v2 -z --branch`,
  `git log --format=<NUL-separated fields> --topo-order` with `%H %P %an %ae %at %s %D`, `git for-each-ref
  --format`, `git diff --patch -z`/`--numstat`, `git stash list --format`, progress on stderr with `--progress`.
- `gh` exposes `gh pr list|view|checkout|create --json ...`, `gh pr checks --json`, `gh issue list --json`,
  `gh auth status` (exit code tells authenticated or not), `gh repo view --json`.
- Applying a hunk or line selection: build a patch and run `git apply --cached` (stage) or `git apply --cached
  -R` (unstage) or `git apply -R` (discard), patch fed on stdin.

## In and out of scope

In: everything in Goals.

Out of scope for v1, with reasons:
- Embedded terminal, built-in text editor beyond the commit message box: the user has their own.
- Submodule management beyond showing them: rare, and `git` handles them through normal commands.
- Git LFS UI: LFS works transparently via `git`; no dedicated panel.
- Accounts, cloud sync, team features, telemetry: against the core direction.
- Non-GitHub forges (GitLab etc.): maintainer chose `gh` only (D3).
- Auto-update: distribution comes later.

## Components

All under `src/`. Each section: what it does, its contract, its traps.

### `src/main.rs`, `src/app/` (shell)

Starts a GPUI `Application` and opens the main window (D1), parses the CLI path argument, owns `AppState` (open repos as tabs, settings,
recent repos). Settings and the recent list live in the OS config dir (`directories` crate) as TOML; nothing
secret is stored. Logging via `tracing` to a rotating file in the OS data dir.

### `src/git/` (Git runner and parsers)

- `runner.rs`: `GitRunner { repo: PathBuf, git: PathBuf }`, `run(args) -> Result<Output, GitError>`, and
  `run_streaming(args, on_progress)` for fetch/push/pull/clone. Sets `GIT_TERMINAL_PROMPT=0` only for background
  refreshes; user-started network commands allow the credential helper's own GUI prompt. Sets `LC_ALL=C` and passes
  `-c core.quotepath=false` for parsed output. **Every read the app starts on its own (refresh, graph, status)
  runs with `GIT_OPTIONAL_LOCKS=0`**, so it never takes `index.lock` behind the user's terminal `git` and never
  rewrites the index, which would also wake the watcher and loop. Every call is recorded in the command log
  (arguments, exit code, stderr, duration; never the environment).
- Locating the binary: `git` on `PATH`, overridable in settings; minimum version checked at start (`git
  --version`, need 2.35+ for the formats used) with a clear message if older.
- Parsers, one per format, each pure (`&[u8] -> Result<T>`) and unit-tested from captured fixtures: `status.rs`,
  `log.rs`, `refs.rs`, `diff.rs`, `stash.rs`, `blame.rs` (later).
- `ops.rs`: typed operations (`stage_paths`, `apply_patch_cached`, `commit`, `checkout`, `merge`, `rebase`,
  `cherry_pick`, `reset`, `stash_*`, `fetch`, `pull`, `push`) that build arg vectors.
- Trap: paths with spaces, unicode and leading `-`: always pass `--` before paths and use `-z` formats.
- Trap: on Windows, avoid a console window flashing per child (`CREATE_NO_WINDOW` creation flag).
- In-progress state (merge, rebase, cherry-pick, revert, bisect) is found from the files `git rev-parse
  --git-path <name>` points at (`MERGE_HEAD`, `rebase-merge/`, `rebase-apply/`, `CHERRY_PICK_HEAD`,
  `REVERT_HEAD`), never by joining `.git/` by hand, so linked worktrees and `$GIT_DIR` work.
- Discard covers every file state: tracked changes via `git restore --worktree --source=HEAD` (or `git apply -R`
  for hunks), untracked files via `git clean -f -- <path>`, a newly added file via `git rm --cached` then clean.
  Each goes through the confirm dialog.
- Line staging builds a patch with recomputed hunk headers and applies it with `git apply --cached
  --whitespace=nowarn`; a selection that would produce an empty or invalid patch is refused in the UI, not sent.

### `src/graph/` (lane layout)

Pure function from the ordered commit list (hash, parents) to rows of lane assignments and edges. Paged: the
layout keeps active-lane state so the next page continues it. Unit-tested on fixtures (linear, merges, octopus,
many parallel branches, orphan roots). `--topo-order` makes `git` walk the whole history before the first line
on repos without a commit-graph file; the first page is therefore measured on the 100k fixture in phase 3, and if
it is slow the app suggests `git commit-graph write` to the user rather than running it (it writes `.git`).
Rendering: GPUI `uniform_list` (virtualised) for rows, lanes painted with
GPUI paths in each row's `canvas`; only visible rows are drawn.

### `src/github/` (GitHub via `gh`)

`GhCli` with `prs()`, `pr(n)`, `checkout_pr(n)`, `create_pr(...)`, `checks(n)`, `issues()`. It runs `gh` in the repo dir with `--json` and parses with `serde`. `gh auth status` decides the panel state:
missing binary, not logged in, or ready. No token is ever read from `gh`.

### `src/watch/` (refresh)

`notify` watcher on the working tree and `.git` (HEAD, refs, index), debounced (~200 ms), triggers a status
refresh; ignores changes the app itself is making. Manual refresh too (F5).

### `src/ui/` (views)

Panels: repo tabs, left sidebar (branches, remotes, tags, stashes, PRs), centre graph, right detail pane
(commit details or working-tree staging), bottom diff and command log. Keyboard: every action reachable
without a mouse; focus visible; shortcuts listed in a help overlay. Built from `gpui-component` widgets (dock, tree, virtual list, input, dialog) with GPUI `Action`s bound to
keys. Text sizes follow the OS scale factor.
Words are in one place (`src/ui/strings.rs`) so translation can be added later; English only in v1.

## Cross-cut

- **Contracts:** none external yet; the app's only consumers are `git` and `gh` CLIs, whose machine formats we
  pin by tests on captured fixtures. A newer `git` changing a format shows up as a parser test failure.
- **Secrets:** none pass through the app. Credentials stay in git's helpers and `gh`'s store.
- **Existing state:** the app writes only what the equivalent `git` command writes, plus its own config file.
  It never writes `.git` directly.
- **Docs:** phase 1 adds `AGENTS.md` (index, gates), `CLAUDE.md` (`@AGENTS.md`), a `README.md` with build and run.
- **Proof:** `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` (parsers, graph layout, ops
  against throwaway repos made with `git init` in a temp dir: never the user's real repos), plus CI on
  Windows/macOS/Linux. UI behaviour is confirmed by running the app.

## Phases

Each phase is commit-sized, its own branch and PR. Gate for all: fmt, clippy, tests green on CI.

1. **Skeleton.** `Cargo.toml` with `gpui` and `gpui-component` pinned by git `rev`, `src/main.rs` opening an
   empty GPUI window; CI installs the Linux deps GPUI needs (Vulkan/X11/Wayland headers); `src/git/runner.rs` with version
   check; command log panel; `AGENTS.md`, `CLAUDE.md`, CI workflow (3 OSes). Proof: window opens; log shows
   `git --version`.
2. **Open repo + status.** Repo picker, recent list, CLI arg; `status.rs` parser; file list of changes;
   watcher refresh. Proof: parser fixtures incl. renames, unicode, conflicts; temp-repo test.
3. **Commit graph.** `log.rs`, `refs.rs`, `graph/` layout, paged virtual list, labels, commit detail pane.
   Proof: layout fixtures; scroll test on a 100k-commit generated repo stays responsive (record the timing and
   date).
4. **Diffs.** `diff.rs`, unified and split views, syntax highlighting (`syntect`), file and commit diffs.
5. **Staging and committing.** Stage/unstage/discard file, hunk, line via `git apply` (from the diff view's
   gutter and selection, keyboard too); discard a hunk; commit, amend, Commit & Push; sign-off and signing follow
   user config; warn before staging a file that still has conflict markers; add untracked files, folders or
   extensions to `.gitignore` from the file menu; skip hooks for one commit on request. Proof: temp-repo tests for
   each, including CRLF files.
6. **Branches, tags, remotes.** Create/checkout/rename/delete branches and tags (lightweight and annotated);
   right-click menus on branches and tags; fetch, pull (merge, rebase, fast-forward only), push with streamed
   progress and cancel; `--force-with-lease` only; set upstream, edit remote URLs, prune merged branches;
   background fetch with an incoming-commits badge; clone with cancellable progress; compare two branches.
7. **History operations.** The write half of the commit right-click menu: checkout, create branch or tag here,
   reset (soft/mixed/hard), revert (a merge keeps its mainline parent), cherry-pick one or several, edit a commit
   message (warning when it is already pushed), squash a range, drop; merge and rebase from the sidebar; stash
   (with or without untracked) and the stash list; export a commit as a patch and apply a patch; take files from
   another branch; in-progress banners with continue/abort and the sequencer's state.
7b. **Git hooks, made visible** (maintainer's request, 2026-12-14; placed after 7 because it reuses phase 6's
   streamed progress and phase 7's banners). Hooks run because the user's git runs them (pre-commit,
   commit-msg, pre-push, post-checkout...), including hook managers that install into `.git/hooks` or
   `core.hooksPath` (Husky, lefthook, pre-commit). Hook output streams live in the operation's progress banner; a
   failing hook shows which hook failed and its full output in plain words, with "Retry" and "Skip hooks and
   retry" (commit and push only, confirmed). A read-only hooks list per repo (from `git rev-parse --git-path
   hooks` and `core.hooksPath`) shows what will run. No prompt hangs: hooks get no TTY (stdin is null) and
   background commands set `GIT_TERMINAL_PROMPT=0`, which stops git's own credential prompt but not a hook that
   reads stdin, so a hook waiting on input ends at EOF. Proof: temp repo with failing and passing pre-commit,
   commit-msg and pre-push hooks, output captured.
8. **Interactive rebase.** Todo list editor (reorder by drag or keys, pick/squash/fixup/reword/edit/drop);
   the todo is fully prepared before starting, then `git rebase -i <base>` runs with `GIT_SEQUENCE_EDITOR` set to
   the app binary in a helper mode (`rustygit --sequence-editor <prepared-todo>`, which copies the prepared todo
   over the file `git` passes and exits). Git runs that value through `sh`, so the exe path is written with
   forward slashes and single-quoted (Windows paths with spaces). **Reword** is not done through `GIT_EDITOR`
   (it is called once per commit with no stable key); instead the todo gets `pick <sha>` followed by
   `exec git commit --amend --file=<msg-file>`, one message file per reworded commit. **Squash/fixup** run with
   `GIT_EDITOR` set to the helper in accept mode (`rustygit --accept-editor`, exits 0 leaving the combined
   message), the message having been edited in the app's list first via the same `exec` amend. Banners for
   `edit` stops and conflicts; continue/skip/abort run with the same environment. Proof:
   temp-repo tests for each action, a mid-rebase conflict, and abort restoring the original HEAD.
9. **Conflicts.** Conflicted file list (`git status` unmerged entries), ours/theirs per file (`git checkout
   --ours|--theirs -- <path>` then `git add`), per hunk by editing conflict markers in the working file, mark
   resolved, continue. Proof: temp-repo tests for each, including a delete/modify conflict.
10. **GitHub via `gh`.** `github/`: pull requests (list, view, check out, create; "start a pull request" from
    a branch's menu), checks and review state, issues; copy a link to a commit, file or branch on GitHub;
    clickable commit ids and URLs in messages; the auth-state panel.
11. **History power.** Search by message, author or id (case, whole word, regex); filters by branch, remote,
    author and file; first-parent and merges-only modes; hidden private refs (setting); compare any two revisions
    or a revision with the working tree; browse the tree at any commit; blame (shaded by age, jump to the commit);
    file history.
12. **Worktrees, submodules, LFS.**
    - **Worktrees, first-class** (maintainer's request, 2026-12-14): a WORKTREES section in the left panel (path,
      branch, dirty/clean, locked, prunable); graph labels mark branches checked out in another worktree; switch
      the window to another worktree, or open it in a new window; "Create worktree from" on branch and commit
      menus (new or existing branch, folder picker, opens after); each worktree's own WIP row and status; remove
      (confirm, keeps the branch; force when dirty, with a second confirm), lock/unlock, prune; checking out a
      branch held by another worktree explains why and offers to switch there. Proof: temp repos with linked
      worktrees.
    - Submodule summary and inline diffs; bare repositories (actions that need a work tree marked).
    - **Git LFS, full** (maintainer's request, 2026-12-14), through the user's `git lfs` via `Runner`: detect LFS
      use (`.gitattributes` `filter=lfs`) and whether git-lfs is installed, with a clear banner and how to
      install when missing; `git lfs install` for the repo when needed (asked); LFS objects fetched on pull and
      checkout with progress; "Track with LFS" / "Stop tracking" on the file and extension menus (`git lfs
      track`, `.gitattributes` staged); LFS files shown as their real content in diffs (image preview for
      images), not pointer text, with an "LFS" badge; file locking (Lock/Unlock in the file menu, locked-by in
      lists, a push blocked by someone else's lock explained); storage use (`git lfs ls-files`, prune) on a repo
      settings page. Proof: tests where git-lfs is installed, skipped with a clear message where not (said so in
      CI).
12b. **Folder views with josh** (D5, D10). Through the `josh` program, run by `Runner` like `gh`: the
    app-installed copy first, then `PATH`; without one the items are greyed out with a one-click "Install josh" (the 13c installer, after a
    confirm), and the rest of the app works exactly the same without it. "Open folder
    as its own repo" (a filtered view with full history; commit there and push back through the user's git),
    combined views of several folders, "Split folder into a new repo", folder-scoped history. Private refs under
    `refs/josh/` only, cleared from the app. Proof: temp-repo tests with a fake `josh` for argv and parsing, and a
    real round trip where josh is installed (skipped with a message where not).
10c. **Pull request filter** (D8). Assigned to you / Review requested from you / All, remembered per repo.
11c. **Pin to left** (D9). Lane 0 reserved for the pinned branch's first-parent line; saved per repo.
13. **Workflow and polish.** Repository tabs, pinned and recent repos, session restore; command palette;
    keyboard-first navigation between graph, files and diff, with a shortcut sheet; back and forward; settings
    page; light, dark and follow-the-OS themes; fonts and interface scale; diff search, word-level highlights,
    collapse to changed lines, image diffs.
13b. **Multiple windows** (maintainer's request, 2026-12-14). File > New Window (Ctrl/Cmd+Shift+N); "Open in new
    window" for a repo, a recent repo and a worktree; drag a tab out to a new window and back; opening a repo that
    is already open focuses that window or tab instead of a second copy; each window has its own tabs, selection
    and layout; repo state, file watcher, git work and the avatar cache are shared per repo across windows (one
    watcher per repo, refreshes reach every window showing it); session restore reopens every window with its
    position, size and tabs; closing the last window quits on Windows and Linux, stays running on macOS. Proof:
    two windows on one repo update together after a commit in either.
13c. **Updates** (maintainer's request, 2026-12-15). One "Updates" page (and a quiet badge when one is waiting):
    Git-eze itself from the private repo's releases (`gh release list/download -R Rix-Group/Git-eze`, SHA-256
    checked, the running binary swapped and the app restarted after a confirm; "gh is needed to update" with the
    next step when gh is missing or signed out); `josh` from josh-project/josh releases into the app data folder;
    `git` and `gh` through their own channel (`git update-git-for-windows`, winget, brew, apt), the exact command
    shown before it runs. Versions read with `--version`, compared by a pure function; checked at most daily, off
    with `no_update_check`. Proof: fixture tests for version parsing and release JSON, a fake `gh` for the
    download and checksum paths, the swap tested on a copy in a temp dir.
13d. **Accounts per repo** (maintainer's request, 2026-12-15: "We need to make it possible to assign different
    `gh auth switch` accounts per repo and same with managing git credentials. Generally, people will just use
    one of each."). D15 B: extra gh accounts in their own `GH_CONFIG_DIR` under the data folder, signed in by
    the user through `gh auth login`; a per-repo picker shown only with more than one account; git's saved
    login chosen per repo with `credential.<url>.username` (and `credential.useHttpPath`) in the local config,
    and an optional local commit identity, behind "Use a different sign-in for this repository". Zero setup
    with one of each. Proof: parser and argv tests, a fake `gh` asserting `GH_CONFIG_DIR`, temp-repo config
    writes.
13e. **Account switcher** (maintainer's request, 2026-12-15: "Is there any way to run multiple gh clis at the
    same time, or in the top make it so you can switch between them easily? And when I open repo, switch.";
    terminals: "Setting, off by default"). Each tab already runs gh with its repository's config folder (13d), so
    several accounts run at once. A switcher in the top bar shows the tab's account and lists every account plus
    "Add another GitHub account"; opening a repository or switching tabs shows its account; "Terminals follow the
    app's GitHub account" (off by default) runs `gh auth switch` in the user's own gh config when that login is
    signed in there. Plus D14's answer: the Windows self-update runs the `.msi`. Proof: pure tests for the
    entries, the shown account, the follow plan, a fake gh asserting `gh auth switch` only with the setting on, the
    msi asset and msiexec argv.
14. **Release.** Packaging (`cargo dist` or similar) and signing for Windows, macOS and Linux. **Windows ships an
    MSI** (D14): `rustygit-<version>-<target>.msi` plus `<file>.sha256` for x86_64 and aarch64, e.g. built with
    cargo-wix (WiX). Note: a per-user install (`ALLUSERS=2` / `MSIINSTALLPERUSER=1`, under
    `%LocalAppData%\Programs`) that needs no admin is preferred so updates don't prompt; consider a "launch
    RustyGit after install" action so the update reopens the app. **14a done (2026-12-15):** a `vX.Y.Z` tag
    builds on the self-hosted Linux runner (`.github/workflows/release.yml`, `packaging/Dockerfile`,
    `packaging/package.sh`): Linux x86_64 and aarch64 `.tar.gz`, Windows x86_64 `.msi` through the GNU target and
    wixl (per-user, `%LocalAppData%\Programs\RustyGit`, fixed UpgradeCode, MajorUpgrade), each with
    `<asset>.sha256`; the updater asks for `x86_64-pc-windows-gnu` (`release::rustygit_target`). Local proof: one
    `docker build` 17m40s of compile (each target 4m40s to 6m20s, apt layer 150s cold), assets 25.5 MB (Linux x64),
    26.1 MB (Linux arm64), 31.9 MB (MSI); the exe from the MSI opened its window here. Shaders compiled on Linux (D16 B): build 27m28s cold for the
    vkd3d stage (vkd3d build 183s); the exe drew a repository correctly. Left: code signing (Windows
    and macOS), macOS assets (no Mac: say so in every release's notes, which the workflow does), Windows arm64
    (`aarch64-pc-windows-gnullvm` needs an llvm-mingw toolchain; not tried), a "launch after install" action
    (wixl has no UI sequence for it), moving `VKD3D_COMMIT` to a vkd3d release once one accepts
    `SV_ClipDistance`. Delete this plan;
    move durable facts into `AGENTS.md` and skills.

Phases 4 and 6 can run in parallel after 3; 10 any time after 2; 8 needs 7; 11-13 after 7.

**Order of work** (2026-12-14): multi-window (13b) shapes the app state: repos keyed by path, each with its
state and watcher, and views per window. Phase 13 (tabs, session restore) must not assume one window, and every
phase before it keeps repo state on `RepoState` rather than the window's `Workspace`.

## Familiarity (maintainer's direction, 2026-12-14)

> "I want the app to feel similar to the reference client so that everything is familiar to me. I've been using the reference client
> solely for 6 years."

So every phase places things where a long-time user of the reference client reaches for them, while the app keeps its own
name, colours, icons and artwork (nothing copied):
- **Layout**: left panel with collapsible LOCAL, REMOTE, TAGS, STASHES, WORKTREES, SUBMODULES, PULL REQUESTS and
  ISSUES sections and a filter box; centre graph with column headers (branch/tag, graph, message, author, date,
  sha); right panel for the selected commit or the working tree; diffs open in the centre.
- **Toolbar** across the top: repository and branch pickers, Undo / Redo, Pull (with a mode dropdown), Push,
  Branch, Stash, Pop, Terminal (opens the OS terminal in the repo), Search.
- **Work-in-progress row** at the top of the graph when the tree is dirty, with a count of changed files; the
  right panel for it shows Unstaged and Staged lists with Stage all / Unstage all and the commit message box
  (summary + description) with Commit and Amend.
- **Right-click menus** on commits, branches, tags, stashes and files with the same kinds of actions (see the
  maintainer's screenshot list in phase 7).
- **Undo / Redo** of the last checkout, commit, reset, branch create/delete and similar, through the reflog.
- **Dark theme by default**, light available.
- **Keyboard**: familiar shortcuts (Ctrl+Enter commit, Ctrl+Shift+S stage all, Ctrl+Shift+U unstage all, Ctrl+P
  palette, Ctrl+F search, Ctrl+Shift+Enter stage-and-commit...). Recorded in `ui/workspace.rs::bind_keys`.

## Feature map (2026-12-14)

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
| Out of scope for now: built-in editor and terminal, git-annex, Markdown/Mermaid previews, permalinks to forges other than GitHub, cloud patches | - |

## Test steps the maintainer can run

1. `cargo run -- C:\repos\RustyGit`: the window opens on this repo; the graph shows the same commits, labels and
   merges as `git log --graph --oneline --all` in a terminal.
2. Edit `README.md`; within a second it appears as modified. Stage one line, commit; the graph shows the new
   commit and `git log -1` in a terminal agrees.
3. Reorder and squash the last three commits in the interactive rebase view; `git log` in a terminal shows the
   new history; abort mid-way restores the original.
4. In settings, point the `gh` path at a file that does not exist: the PR panel says GitHub is unavailable and
   how to fix it; staging and committing still work. Clear the setting: PRs appear without restarting. (Not
   `gh auth logout`: the test must not change the real login.)
5. Push a branch from the app over SSH or HTTPS: it uses the existing credential setup with no prompt from
   RustyGit itself.
6. Each action above appears in the command log with the exact command; pasting it into a terminal does the
   same thing.
