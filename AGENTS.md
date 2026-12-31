# Git-eze: agent guide (the index)

Guidance for Claude Code, Codex and any other agent here. (`CLAUDE.md` imports this file via `@AGENTS.md`.) An index
here, the full rules in `rulebook/`, the reasoning in skills, the maintainer's answers in `decisions/`. Work in
flight: [plans/README.md](plans/README.md); tracking per the gitignored `PROJECT.md`.

**This file is the INDEX. Every rule it names is written out in full, with its reason, in `rulebook/<topic>.md`.
Before working in an area, READ ITS RULEBOOK FILE AND ITS SKILL** (the map below).

## This file is written by agents, and it can be wrong

Every word here, in `rulebook/` and in `.claude/skills/` was written by an agent. **The maintainer is the authority.
When a rule blocks the work, contradicts the code, or asserts a reason with no evidence, ASK** (in the plan, or in
`decisions/`). When a challenge is upheld, fix the rule in the same change, where it is written, and say so in the
commit.

## Where things live (and nowhere else)

| Home | What goes there |
| --- | --- |
| `AGENTS.md` | This index: the non-negotiables, the rules every change is bound by, the map. Under 20 KB. |
| `rulebook/*.md` | The full rules, by topic, each with its reason and (where the maintainer decided it) the date. |
| `.claude/skills/git-eze-*/SKILL.md` | The reasoning behind a subsystem, and the workflows. The `description` says WHEN to use it. |
| `.claude/rules/*.md` | Short path-scoped notices loaded when matching files are touched. Pointers only. |
| `GLOSSARY.md` | One word per thing. Read before naming anything; edit its row in the same commit as a rename. |
| `decisions/` | One file per feature: the maintainer's decisions worth keeping, and open questions about no plan. |
| `plans/` | Work in flight and its questions. Deleted when it lands. |
| `issues/` | Faults in something we depend on (`gpui-kit`, `git`, `gh`, `claude`): the report, reproduction, workaround. A defect in THIS app is fixed, never filed there. |
| `agent-messageboard.md` | UNTRACKED, live only: what each agent is doing now. |

**No agent memory store.** Auto memory is off in `.claude/settings.json`. Anything worth keeping goes in one of the
homes above, in the change that taught it. Skills, rulebook files and the glossary are living documents: the change
that makes one wrong updates it in the same commit.

## The map: read these before working in an area

| Area | Code | Rulebook | Skill |
| --- | --- | --- | --- |
| Agent process: asking, plans, commits, git, the board | | `rulebook/agent-process.md` | |
| Structure, toolchain, the gates, licence | `Cargo.toml`, `src/lib.rs`, `src/main.rs` | `rulebook/project-and-stack.md` | `git-eze-gate-and-structure` |
| Git runner, parsers, typed reads and writes | `src/git/`, `src/graph/` | `rulebook/git-integration.md` | `git-eze-git-integration` |
| UI: views, layout, theme, strings, keys | `src/ui/`, `src/app/` | `rulebook/ui.md` | `git-eze-ui-and-layout` |
| CI, cross-builds, releases, installers | `.github/workflows/`, `ci/`, `packaging/` | `rulebook/project-and-stack.md`, `rulebook/dependencies.md` | `git-eze-ci-and-release` |
| Network and privacy: no login, author pictures, updates | `src/avatar/`, `src/updates/`, `src/app/settings.rs` | `rulebook/network-and-privacy.md` | |
| AI assistance: provider calls, what is sent, AI tasks | `src/ai/`, `src/cli/groups/ai.rs`, `src/ui/tab/ai.rs`, `ai_assist.rs` | `rulebook/network-and-privacy.md` | `git-eze-ai` |
| Command line, control channel, Claude Code plugin | `src/cli/`, `src/control/`, `plugin/` | `rulebook/cli.md` | `git-eze-cli` |
| Providers (forges): the `Forge` trait, backends, capabilities | `src/forge/` | `rulebook/forges.md` | `git-eze-forges` |
| Built-in terminal | `src/terminal/`, `src/ui/terminal*` | `rulebook/git-integration.md`, `ui.md` | `git-eze-terminal` |
| Dependencies, Dependabot, moving `gpui-kit` | `Cargo.toml`, `.github/dependabot.yml` | `rulebook/dependencies.md` | |

### Code map

| Path | What |
| --- | --- |
| `src/lib.rs` | The library both programs share (every module below). |
| `src/main.rs` | The app: starts GPUI, binds the keys, opens the windows (`ui::app_state::open_initial`); `git-eze <command>` hands over to the command line (`cli::is_cli_call`). |
| `src/cli/`, `src/bin/git-eze-cli.rs` | The command line `git-eze-cli` (a console program): `table.rs` (every command, the one source for help and schema), `args.rs` (clap), `output.rs` (the `--json` envelope, schema `git-eze.cli/1`), `exit.rs`, `context.rs`, `groups/` (thin: call the same typed function the app calls, shape the answer). Never imports the UI kit. |
| `src/git/` | `runner.rs` (spawning, `Mode`, `CommandLog`), one parser per format (`status.rs`, `log.rs`, `refs.rs`, `diff.rs`, `patch.rs`), `repo.rs` (typed reads, `testutil`), `ops.rs` and `branch_ops.rs` (typed writes), `history.rs` (reset, revert, cherry-pick, drop, patches, in-progress operations), `push_config.rs` (where a push goes), `reflog.rs` (undo/redo), `stash.rs`, `hooks.rs`, `oid.rs` (object ids of any length, `ObjectFormat`), `rebase.rs` (interactive rebase; the binary is its own sequence editor, `--sequence-editor`), `conflict.rs` (stages, markers as bytes, resolutions), `search.rs` (commit search), `blame.rs`, `file_history.rs`, `compare.rs` (two revisions, checkout a file from one), `worktree.rs`, `submodule.rs`, `lfs.rs` (Git LFS through `git lfs`), `credentials.rs` (per-repo saved login and identity, local config only); `repo.rs` also writes the commit-graph cache for slow repos (the one automatic write, `rulebook/git-integration.md`). |
| `src/ai/` | AI assistance through the user's `claude` or `codex`, or a hosted service with their key (`hosted/`) (`decisions/ai-assist.md`): `mod.rs` (`Profile`, `AiSettings`, `RepoAi`, `profile_for`, `ready`), `claude/` and `codex/` (`args.rs` argv with no tools, `model.rs` parsers, fixtures), `context.rs` (privacy filter, `Limits`, `Prepared`), `secrets.rs`, `tasks/` (one per feature: instructions, schema, `parse`), `locate.rs`, `program.rs` (shared), `fake.rs` (`FakeClaude`). |
| `src/graph/` | Pure lane layout, paged. |
| `packaging/`, `RELEASING.md` | Release builds: `package.sh <target> <dist>` on each platform's own runner (Linux x86_64/aarch64 and macOS aarch64 `.tar.gz`, Windows x86_64 and arm64 MSVC `.msi` packed by wixl (`windows/msi.sh`, a Linux job) from `windows/git-eze.wxs`, `<asset>.sha256`), each with the pinned PDFium library beside the program; run by `.github/workflows/deploy.yml` on a `vX.Y.Z` tag. |
| `src/forge/` | Providers behind one `Forge` trait (`mod.rs`: `ForgeKind`, `Target`; `types.rs` neutral types; `capabilities.rs`; `dispatch/`: starting a CI run). `forge/github/`: GitHub through the user's `gh`: `signin_flow.rs` (the sign-in dialog's screens), `token_login.rs` (paste to gh's stdin, browser sign-in, repo-local `gh auth git-credential` helper, `auth status` check), `permissions.rs` (fine-grained permissions per feature, refused-write reading), `args.rs` (argv), `model.rs` (`--json` parsers, fixtures in `fixtures/`), `text.rs`, `signin.rs` (`gh auth status --json`, sign out), `accounts.rs` (accounts per repo: `GH_CONFIG_DIR` folders, D15; the top-bar switcher, `gh auth switch`), `Gh` and `availability`. `forge/gitlab/`: GitLab through the user's `glab` (`args.rs`, `model.rs` REST JSON parsers with fixtures, `permissions.rs` token scopes, `Gl`, `fake::FakeGlab`). `signin.rs`: the sign-in dialog's per-provider calls. |
| `src/josh/` | Folder views through the `josh` program: `locate` (app tools folder, then `PATH`), `args.rs` (argv, filter text), views in an app folder (`staging.git` + josh's `work` clone), `open_view`, `update`, `write_back`, `split`, `clear`; `fake::FakeJosh`. UI in `ui/tab/folders.rs`. |
| `src/control/`, `src/ui/remote.rs` | The control channel to the running app (no network): a per-user named pipe (DACL for the current user only) or Unix socket (peer uid checked), a per-start token in `control.json`, the closed `Request` enum; `ui::remote` runs requests on the main thread. Also single instance. |
| `plugin/`, `.claude-plugin/marketplace.json` | The Claude Code plugin `git-eze`; its skill files are generated by `git-eze-cli skill render` (never edited by hand); installed from this repo, never published. |
| `src/updates/` | Updates through `gh`: `version.rs` (`--version` and tag parsing, compare), `direct.rs` (the app's own releases without gh), `notes.rs` (changelogs), `release.rs` (`gh release --json`, asset names per platform, argv), download + SHA-256 check, `tar` unpack, the Windows `.msi` run by `msiexec` (D14), josh install, self-update swap, update commands. UI in `ui/tab/updates.rs`. |
| `src/avatar/` | Author pictures: GitHub noreply, then `gh api` commit author, then Gravatar; disk cache. |
| `src/app/` | Settings (TOML in the OS config dir), the session (`session.rs`), which tabs show which repo (`hub.rs`), per-repo state, file tree layout, time formatting, `i18n.rs`, links in messages (`links.rs`), fuzzy ranking (`palette.rs`), back / forward (`nav.rs`), text finding (`find.rs`), which file changes refresh a repo (`watch_filter.rs`), the editor's file reads and writes (`file_edit.rs`, the only writer of working-tree files), word completion (`autocomplete.rs`), saved flows (`flows/`: `file.rs`, `plan.rs`, `run.rs`). `assets/`: themes (`themes/`, generated) and the app icon (`icon/`, embedded by `build.rs`). |
| `src/ui/` | `app_state.rs` (what every window shares: settings, repo watchers, windows, session), `shell.rs` (a window: its tabs), `keymap.rs` (every command and its keys: one table for bindings, palette and shortcut sheet). Views (`tab.rs`, the repository tab, and its parts in `tab/` (`staging`, `branches`, `history`, `github`, `settings` and the rest), `settings_index.rs` (Settings groups, items, search), `graph_view.rs`, `autoscroll.rs`). `status.rs` (status colours and icons), `layout.rs` (sizes, breakpoints, splitters). Words: `locales/`. |

## Non-negotiables

Full text and reasons: `rulebook/network-and-privacy.md`, `rulebook/project-and-stack.md`,
`rulebook/git-integration.md`, `rulebook/ui.md`.

- **One implementation, two front ends.** A CLI command calls the same typed function the app calls; logic one
  side needs that sits in `src/cli` or `src/ui` moves down into `src/git`, `src/forge`, `src/josh`,
  `src/updates` or `src/app` first (`rulebook/cli.md`).
- **No credential is kept.** Git work runs the user's `git`; GitHub work runs the user's `gh`; AI work runs the
  user's own AI command-line program (`claude` or `codex`), which signs in itself, in a terminal, while
  the app reads only who is signed in. The app never
  stores, logs or sends a credential anywhere except handing it straight to the user's git or gh, which keep it (a
  pasted token goes to `gh auth login --with-token` on stdin, 2026-12-15; a token, or a name and password for any
  HTTPS remote, to `git credential approve` on stdin, 2026-12-22: "We should allow for HTTPS passwords also,
  however by default we want to offer PAT tokens"). **The app's only network of its own is author pictures**
  (maintainer's request, 2026-12-14): public images over HTTPS with no credentials, from GitHub (`avatars.githubusercontent.com`,
  `github.com/<login>.png`) or Gravatar (sent a SHA-256 of the email), cached on disk, and off when
  `no_avatars = true` in settings. Anything else that needs the network goes through `git` or `gh`.
  Pictures in pull request and issue text come through the provider's `gh api` or `glab api` (D1,
  `decisions/pr-and-issue-views.md`); a picture on another host stays a link.
  AI assistance (maintainer's request, 2026-12-15; `decisions/ai-assist.md`, D7) runs the user's AI program through
  `Runner` with no tools, on a user action only; it shows when a signed-in provider is found, says once what is
  sent, can be turned off globally and per repository, and never sends ignored, binary or secret-looking files.
  A hosted AI service the user set up (D11, "We can offer direct calls out", maintainer, 2026-12-22) is called over
  HTTPS the same way; its key is the one secret the app keeps, in the system's credential store only.
  Filtered history views (a folder as its own repo) run the `josh` program the same way, through `Runner`
  (maintainer's decision, 2026-12-15, replacing the built-in `josh-core`). Updates to the app itself and to
  `git`, `gh` and `josh` are fetched through `gh`, after the user confirms; without a working `gh`, the app's own
  come straight from GitHub over HTTPS, no credential sent (`updates::direct`; "We can offer direct calls out",
  maintainer, 2026-12-22).
  **Bitbucket Cloud is the explicit exception** (maintainer, 2026-12-16): its API uses a saved credential
  from the user's `git credential fill` for one HTTPS exchange to `api.bitbucket.org`, with no token storage,
  credential logging or redirects (`rulebook/network-and-privacy.md`). Git owns account selection per repo.
- **MIT licensed, our own code only.** Code under a copyleft licence (AGPL and the like) is read for ideas only,
  never copied or translated. Other clients are a reference for features and workflow, never for look or branding.
- **Commands are argument vectors**, never shell strings. User text goes in as an argument or a file
  (`git commit -F`); paths come after `--`.
  For tea only, PR descriptions, comments and review text may be arguments (maintainer, 2026-12-16);
  they remain visible in the command log and to process inspection. Tokens are never covered by this exception.
- **Parse machine formats only** (`-z`, `--porcelain=v2`, `--format` with separators, `gh --json`). Each parser is
  a pure function with fixture tests in its own module.
- **Background reads use `Mode::Background`** (`GIT_OPTIONAL_LOCKS=0`, no prompts) so the app never takes
  `index.lock` behind the user's terminal. Only user actions use `Mode::User`.
- **Every command is logged** through `Runner` into the `CommandLog`. Never spawn `git`/`gh`/`josh` any other way. What is typed
  in the terminal is never logged.
- **Never edit git's pointers or staging area** (refs, HEAD, index, config): those change only through the user's
  `git`, and in-progress state is found with `git rev-parse --git-path`. `josh` may add objects to the user's
  object store and keep private refs under `refs/josh/` (never shown as branches, clearable by the app)
  (maintainer's decision, 2026-12-14; reason in `rulebook/git-integration.md`). Before a destructive action the
  app writes a backup ref `refs/git-eze/backup/<time>-<action>/<what>` with the user's `git update-ref`: hidden,
  listed in the timeline, removed after 30 days, clearable (decisions/next-features.md D1, D2, 2026-12-15).
  Stack parents are repository-local `branch.<name>.stackParent`, read and written only through the user's
  git; old app settings migrate without being cleared until the import succeeds (maintainer, 2026-12-16).
- **Tests never touch a real repo**: they use `tempfile` repos built by `git::repo::testutil`.
- **No blocking work on the UI thread**: git, provider and network calls are `async fn`s awaited in `cx.spawn`;
  `background_spawn` is for CPU or local-disk work only (`ui::background_work` lists each; `rulebook/ui.md`).

## Rules every change is bound by

**Read before you edit**: before the first edit, read the rulebook file and skill for every map row the change
touches. Re-read when the change spreads into a new area.

**The message board**: a line under `## Tasks In Progress` in the untracked `agent-messageboard.md` at the main
checkout's root while you work; shared or heavy work under `## Important info` before it starts. Edit only your own
lines.

**Running and checking** (full text in `rulebook/project-and-stack.md`)
- **The gates**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. A pull request's CI runs
  them on x86_64 Linux only (GitHub's `ubuntu-latest`, cargo cache); a version tag (`deploy.yml`) runs clippy and
  nextest on native x86_64/aarch64 Linux, Windows (MSVC) and macOS runners, each building its asset, then releases.
  Only those two workflows start CI: never start a run by hand on a branch with no PR.
- **App runs use throwaway data**: set `GIT_EZE_CONFIG_DIR`, `GIT_EZE_CACHE_DIR` and `GIT_EZE_DATA_DIR` under the scratchpad; a
  leak into the real data is removed at once and the maintainer told. They run hidden, never on the maintainer's
  screen or taking the focus (`rulebook/project-and-stack.md`).
- **Verified means** the gates are green AND a UI change has been run and looked at. Say what was run and what was
  not. A run over 30 minutes is asked for first.
- Never silence a clippy lint to pass; an `#[allow]` is a last resort with its reason beside it, approved by the
  maintainer.

**Git** (full text in `rulebook/agent-process.md`)
- **You are not the only writer. Stage files BY NAME**: never `git add -A`/`.`, `commit -a`, `stash`,
  `reset --hard`, `checkout .`, `clean -f`. Read `git diff --staged` before every commit.
- **Never run a whole-tree writer** (`cargo fmt`) while another writer is active; `rustfmt` your own files instead.
- **Commit at every coherent step, on the current branch**: conventional messages with a body saying what and why,
  and a `Co-Authored-By:` trailer naming your model.
- **The first pull request into `develop` after a release bumps the version** (`RELEASING.md`): when `develop`'s
  version already has its tag, yours is the one.
- **Push only your own branches**, never `develop`, `uat` or `main`; no force push. **Pull requests target `develop`**;
  `main` only receives releases from `develop` (maintainer's decision, 2026-12-14). Fill every section of
  `.github/PULL_REQUEST_TEMPLATE.md`. Merging is the maintainer's, and **only after every check has passed**
  (`gh pr checks`); never `gh pr merge --auto`, which merges at once when auto-merge is off.
- Never commit `target/`, `PROJECT.md`, `.claude/settings.local.json`, secrets or user data.

**Naming**
- **Never name another Git client product** in any file or commit message; say "the reference client".
- Read `GLOSSARY.md` before naming; one word per thing.

**Decisions and direction**
- **Do what was asked, and keep the look of what it touches.** A redesign is offered, never shipped unasked.
- **Don't revert a direction the maintainer chose**; report the finding.
- **Fix the root cause**, never a tuned timeout or retry. A workaround is the maintainer's call.
- **A fix that failed twice means stop guessing and search the web**: GPUI is pre-1.0.

**Product** (full text in `rulebook/ui.md`)
- All user-visible words in `locales/en/main.ftl` (names: `ui/strings.rs`); colours from the theme; dark by default, light available.
- Every action reachable by keyboard; a confirmation for every destructive action.
- **Simple by default** (maintainer, 2026-12-15): do it, don't explain it; one question at a time; good defaults with
  "More options"; no machinery on screen; ask at the moment of need; Settings is for changing your mind; plain
  words; count clicks and words. The eight rules: `rulebook/ui.md`, "Simple by default".
- **`gpui-kit` 1.0 is the single UI dependency**; move its version on purpose, in its own commit, and run the app
  after (`rulebook/dependencies.md`). A new dependency is vetted first and a new manifest owes a Dependabot entry.

## Asking the maintainer: in the plan, or in `decisions/`

A question that is genuinely the maintainer's goes in THAT PLAN's `## Maintainer decisions` when it is about work in
flight, otherwise as a `### D<n>` entry in `decisions/<feature>.md` (from `decisions/TEMPLATE.md`). **Then carry on
with whatever does not depend on it.** One format: the question in one plain sentence; `**Evidence:**` with a
source; two to four options, each with `Example:` and `Drawback:`; a `**Recommendation:**` with one reason; an empty
`**Answer:**`. No jargon. The lifecycle is `decisions/README.md`.

## What this repo leaves out, and why

- **No hooks yet** (`.claude/hooks/`): agent hooks are usually Bun scripts aimed at web apps; this repo has no
  Bun. The rules they enforce are followed by hand (see `decisions/standard-adoption.md`).
- **No sync engine, SSE, Docker, `/healthz` or server observability**: the app has no server. "Nothing the user does
  is lost" applies as: a refused git write is shown with its stderr, never swallowed.
- **Web-only rules** (Next.js, shadcn, next-intl, zod, Playwright, mobile widths) are swapped for GPUI, `gpui-kit`,
  `locales/` and screenshots of the real window.
