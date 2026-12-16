# Git-eze CLI and the Claude Code plugin

status: built (2026-12-16) on `phase/22a-cli`, all phases; open: D5 to D7, the items "Not verified" below, the PR into `develop`.
names: copied from `plan/cli-and-plugin` with the rename applied (`plans/rename-git-eze.md`): the programs are
`git-eze` and `git-eze-cli`, the env vars `GIT_EZE_*`, the plugin and skill `git-eze`. The maintainer's quote
below keeps its original words. D1 to D4 answered by the maintainer (2026-12-15): two programs with
shared code, the plugin installed straight from this repo (not published), the full live GUI link in v1, every
command group released together.
branch: written on `plan/cli-and-plugin`; tracked here on `plan/forges-and-next`. Built on `phase/22a-cli` (from
`phase/21b-edit`), one commit per phase.
supersedes: nothing. Builds on `plans/git-eze.md` (phases 1 to 13f).

## Why (the maintainer's direction)

> "Make git-eze have its own CLI for everything, so agents can manage and modify git-eze as well as a plugin that
> adds a skill called `git-eze` so Claude could manage git-eze's settings and actions etc through the CLI."
> (maintainer, 2026-12-15)

So two deliverables:

1. **A command line for everything the app does**: its settings (app-wide and per repository), its repositories
   (recent, pinned, open), its windows and tabs, and the git and GitHub actions the app offers, with machine
   output an agent can read.
2. **A Claude Code plugin** with one skill, `git-eze`, that tells Claude when and how to use that command line
   safely.

The CLI is not a second implementation. Every subcommand calls the same typed functions the GUI calls
(`git::repo::Repo`, `git::ops`, `git::branch_ops`, `git::history`, `git::reflog`, `github::*`, `josh::*`,
`updates::*`, `app::settings`), through the same `Runner`, so the command log, `Mode`, argument-vector and
no-credential rules hold unchanged. A CLI that drifted from the GUI would be worse than none: an agent would be told
one thing works and the user would see another.

## Orientation (what exists today, read before building)

- `src/main.rs`: one binary. Before GPUI starts it checks `git::rebase::helper_main`, so `git-eze
  --sequence-editor <prepared> <todo>` already runs as a headless helper and exits. The first other argument is a
  repository path (`open_initial`). The CLI's dispatch slots in at the same place.
- `#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]` (`src/main.rs:3`): a release
  build on Windows is a GUI-subsystem program, so **it has no console: `println!` from it goes nowhere when run from
  a terminal**, and the terminal does not wait for it to exit. This is the main technical fact behind D1.
- `app::settings::Settings` and `RepoPrefs` (TOML, `settings.toml` in `config_dir()`, overridable with
  `GIT_EZE_CONFIG_DIR`), saved write-then-rename (`Settings::save_to`). The GUI changes settings only through
  `ui::app_state::update_settings`, which saves and re-applies in every window. **No watcher reads the file
  back today**: an outside edit is overwritten by the next GUI save.
- `app::session::Session` (windows, tabs, bounds), `app::hub::Hub` (which views show which repository),
  `ui::app_state` (windows, watchers per repository, `open_window`, `add_tab_to`, `focus_view`).
- `ui::keymap::commands()`: the one table of user commands (label from `ui::strings`, keys, context, action). It
  has **no stable machine name** today; labels are English UI words, and many commands are view navigation
  (`SelectNext`, `FileNext`, `FocusDiff`) with no meaning outside a window.
- `git::runner::{Runner, CommandLog, Mode}`: the only spawn point. `CommandLog` is in memory per window; nothing
  persists it.
- Typed writes live outside the UI (`git::ops`, `git::branch_ops`, `git::history`, `git::stash`, `git::rebase`,
  `git::conflict`, `git::worktree`, `git::lfs`, `github::args`, `josh::*`, `updates::*`). A few flows still sit in
  `ui::workspace::*` (confirm-then-run sequences, `run_write`); phase 2 moves the non-UI half down.

## Goals

1. `git-eze <group> <verb> [args]` reaches every setting and every action the app offers, except pure view
   navigation (which is listed as UI-only on purpose, never silently missing).
2. Every command takes `--json` and prints one documented, versioned object; exit codes are stable and documented.
3. Destructive commands never run without `--yes`; each has `--dry-run`, which prints the exact git or gh argument
   vectors it would run and what would be lost (the same facts the GUI's confirmation names).
4. `git-eze help --json` and `git-eze schema` describe every command, its arguments, its output shape and
   whether it is destructive, generated from the same table the code dispatches on.
5. When the GUI is running, commands that change what a window shows (open a repository, focus a tab, change the
   theme or a setting) show up in the open windows at once (D3).
6. A Claude Code plugin, `git-eze`, ships a `git-eze` skill whose command reference cannot drift from the CLI it
   describes.
7. No new network, no credentials: the CLI runs the user's `git`, `gh` and `josh` exactly as the GUI does.

## Out of scope (v1)

- A TUI or interactive prompts in the CLI (every question is a flag; a missing required choice is an error that
  names the flag).
- Remote control over the network, or from another user account. The control channel is local and per user.
- Scripting the GUI's view state (selection, scroll, which diff pane has focus).
- An MCP server. The skill drives the CLI through the Bash tool; an MCP wrapper can come later if asked.

## Research (2026-12-15)

**Claude Code plugins** (docs read 2026-12-15):
- Layout: a plugin is a folder with an optional `.claude-plugin/plugin.json` (only `name` is required; kebab-case;
  every component is namespaced under it, so the skill is invoked as `git-eze:git-eze`) and components at the
  plugin root: `skills/<name>/SKILL.md`, `hooks/hooks.json`, `bin/` (on the Bash tool's `PATH` while enabled).
  `${CLAUDE_PLUGIN_ROOT}` is substituted in skill bodies. A `CLAUDE.md` at a plugin root is not loaded.
  Source: https://code.claude.com/docs/en/plugins-reference (fetched 2026-12-15).
- `version` in `plugin.json` pins users to that version until it changes; omit it to track commits. Do not set it
  in both `plugin.json` and the marketplace entry. Source: same page, and
  https://code.claude.com/docs/en/plugins/host-marketplace.md ("Release a new version").
- A marketplace is a repo with `.claude-plugin/marketplace.json` (`name`, `owner`, `plugins[]` each with `name` and
  `source`; a relative `source` is written from the marketplace root, never with `..`). Users run `claude plugin
  marketplace add <owner>/<repo>` then `claude plugin install <plugin>@<marketplace>`. `claude plugin validate
  <dir>` checks manifests (`--strict` turns warnings into failures, for CI). A plugin can also live in a
  subdirectory of another repo (`git-subdir` source). Source: https://code.claude.com/docs/en/plugin-marketplaces
  (fetched 2026-12-15).
- **Private repositories**: Claude Code runs the user's `git` non-interactively with whatever credentials the
  machine holds; it has no token of its own and `marketplace.json` has no field for one. For GitHub `owner/repo` it
  tries SSH first, then HTTPS; HTTPS works when a credential helper already stores a credential, e.g. after `gh auth
  login` and `gh auth setup-git`. `CLAUDE_CODE_PLUGIN_PREFER_HTTPS=1` skips the SSH probe. Background auto-update is
  off by default and fails quietly (keeping the old copy) when the helper would have to prompt. Source:
  https://code.claude.com/docs/en/plugins/host-marketplace.md ("Grant access to a private marketplace"). This fits
  the app's model: the user's `gh` sign-in is already the way Git-eze reaches its private releases.
- Plugin names starting `claude-`/`anthropic-` are refused; `git-eze` is fine. claude.ai organization sync rejects a
  plugin with a top-level `bin/`, so the plugin ships no binary there (the skill finds the installed app instead).
  Source: plugins-reference "name" and host-marketplace "Distribute through organization settings".

**Skill authoring** (how
a skill is written): the `description` says WHEN to use it, in the user's words; one job; under ~30 KB; progressive
disclosure (a short `SKILL.md`, details in referenced files); `last-verified:` under the frontmatter.

**Crates** (to be vetted per `rulebook/dependencies.md` in the phase that adds them):
- `clap` 4 (derive): MIT OR Apache-2.0, the de facto Rust argument parser; generates help and can be walked at run
  time (`Command::get_subcommands`, `get_arguments`) to produce `help --json` and `schema`. Cost: compile time and
  binary size (a few hundred KB). Hand-rolled parsing would avoid the dependency but must re-implement help,
  errors, `--` handling and the walkable model; with ~100 subcommands that is a second parser to keep correct.
  Recommendation in the plan: `clap` with `default-features = false, features = ["std", "derive", "help", "usage",
  "error-context"]`, vetted at phase 1.
- `interprocess` 2.x: local sockets over named pipes (Windows) and Unix domain sockets (Unix). The licence field
  changed across releases (MIT, then MIT/Apache, the 2.4.x README says 0BSD OR Apache-2.0); all compatible with MIT,
  but the exact version's `Cargo.toml` is checked at vetting. Sources: https://docs.rs/crate/interprocess/2.4.2/source/README.md,
  https://lib.rs/crates/interprocess (2026-12-15). The alternative is `std::os::unix::net` on Unix plus a small
  Windows named-pipe module over `windows-sys` (already in the tree through GPUI); decided in phase 4.
- No new crate for JSON (`serde_json` is in the tree) or TOML (`toml`).

## Design

### The binary: one program or two (D1)

The recommended shape is **one Cargo package, two binaries built from the same crate**:

- `git-eze` (GUI subsystem on Windows, as today): no arguments or a path opens the GUI, as today; `git-eze
  <subcommand>` also works (on Windows it re-launches the console binary below with the same arguments and relays
  its exit code, so a desktop shortcut and a terminal both behave).
- `git-eze-cli` (`[[bin]]` in the same `Cargo.toml`, `src/bin/git-eze-cli.rs`, console subsystem everywhere): the
  CLI proper. On macOS and Linux it is a thin name for the same code; the installers put it on `PATH`.

Both call one `cli::main(args) -> ExitCode`. This keeps "one implementation" while avoiding the Windows console
problem (a GUI-subsystem program cannot print reliably to the terminal that started it; `AttachConsole` works for
output but the shell does not wait for the process, so exit codes and piping break). The other shapes are weighed
in D1.

`--sequence-editor` stays in the GUI binary's `helper_main` (git invokes the path it was given), and moves to
`cli::helpers` so both binaries share it.

### Module layout

```
src/cli/
  mod.rs        main(args) -> ExitCode: parse, pick output mode, dispatch, print, map errors to codes
  args.rs       the clap tree (derive), one enum per group
  table.rs      the command table: id, group, verb, summary, destructive?, needs_repo?, gui_effect?, output type
  output.rs     Envelope { schema, ok, command, data | error }, human printers, JSON printer
  exit.rs       ExitCode constants (documented in schema)
  context.rs    resolve --repo (flag, then GIT_EZE_REPO, then cwd's toplevel), load Settings, build Runner + log
  groups/       settings.rs repo.rs window.rs status.rs stage.rs commit.rs branch.rs ... (thin: parse -> typed call)
  control.rs    the client side of the control channel (D3)
  skill.rs      `git-eze skill print|path|check` (the skill text is compiled in with include_str!)
src/control/    the server side, run inside the GUI (D3); protocol types shared with cli::control
plugin/         the Claude Code plugin (D2)
```

`src/cli` never imports `gpui_kit`. A test greps for it, as the git modules' independence is kept today.

### Command groups

Names follow `GLOSSARY.md` (one word per thing: `repo`, `stash`, `worktree`, `folder-view`, `pull-request`
aliased `pr`). Each line is `git-eze <group> <verb>`; all take `--repo <path>` where they need a repository, and
`--json`.

| Group | Verbs | Calls |
| --- | --- | --- |
| `settings` | `list`, `get <key>`, `set <key> <value>`, `reset [<key>]`, `path`; `--repo <path>` switches to that repo's `RepoPrefs` | `Settings::load/save_to`, `Settings::update_repo`; keys are the serde field names (`theme`, `pull_mode`, `ui_scale`...) |
| `theme` | `get`, `set dark|light|system`, `toggle` | sugar over `settings set theme` |
| `account` | `list`, `get`, `use <login>` (per repo), `follow-terminals on|off` | `github::accounts` (logins only, never a token) |
| `repo` | `list [--recent|--pinned|--open]`, `open <path>`, `pin`, `unpin`, `forget`, `info` | `Settings::{recent,pinned,toggle_pin,touch_recent}`, `Repo::open`; `open` and `--open` go through the GUI (D3) |
| `window` | `list`, `new [<path>]`, `focus <id>` | control channel only |
| `tab` | `list`, `open <path> [--window <id>]`, `focus <id>`, `close <id>`, `move <id> --window <id>|--new-window` | control channel only (`app_state::add_tab_to`, `focus_view`) |
| `status` | (none) | `Repo::status` |
| `log` | `[--limit] [--first-parent] [--merges-only] [<rev>]` | `Repo::log_page` |
| `diff` | `[--staged] [<rev>] [-- <path>...]` | `Repo::patch` |
| `stage` / `unstage` | `<path>...`, `--all`, `--patch <file>` (a hunk patch, as the GUI builds) | `git::ops` |
| `discard` | `<path>...` (destructive) | `Repo::discard` |
| `commit` | `-m|--file`, `--amend`, `--all`, `--no-verify` (destructive-ish, needs `--yes`), `--push` | `git::ops::commit` |
| `branch` | `list`, `create`, `rename`, `delete` (destructive; `--force` needs a second `--yes-unmerged`), `upstream` | `git::branch_ops` |
| `checkout` | `<branch|rev>`; `--detach` | `branch_ops` |
| `tag` | `list`, `create [-a -m]`, `delete`, `push` | `branch_ops` |
| `remote` | `list`, `add`, `set-url`, `remove` | `branch_ops` |
| `fetch` / `pull` / `push` | `[--remote] [--all]`; `pull --mode`; `push --force-with-lease` (destructive) | `branch_ops` with `run_streaming`; progress to stderr |
| `merge` / `rebase` | `<rev>`; `rebase --interactive --todo <file>`; `continue`, `skip`, `abort` | `git::history`, `git::rebase` (the app writes the todo; `--todo` takes the same format `rebase::Todo` parses) |
| `cherry-pick` / `revert` / `reset` / `drop` | `<rev>...`; `reset --soft|--mixed|--hard` (hard destructive) | `git::history` |
| `stash` | `list`, `save [-m] [--untracked]`, `apply`, `pop`, `drop` (destructive), `show` | `git::stash` |
| `undo` / `redo` | `--dry-run` shows the reflog step | `git::reflog::plan` (refuses past a push, as the GUI does) |
| `conflict` | `list`, `take ours|theirs <path>`, `resolve <path>`, `unresolve <path>` | `git::conflict` |
| `worktree` | `list`, `add`, `remove` (destructive), `lock`, `unlock`, `prune` | `git::worktree` |
| `submodule` | `list`, `update` | `git::submodule` |
| `lfs` | `status`, `track`, `untrack`, `locks`, `lock`, `unlock` | `git::lfs` |
| `folder-view` | `list`, `open <folder>...`, `update`, `write-back`, `clear` (destructive) | `josh::*` |
| `pr` | `list [--assigned|--review-requested|--all]`, `view`, `checkout`, `create`, `checks` | `github::args` + `Gh` (no create/merge in tests) |
| `issue` | `list`, `view` | `github` |
| `search` | `<text> [--author] [--regex]` | `git::search` |
| `blame` / `file-history` / `compare` | as the GUI | `git::blame`, `git::file_history`, `git::compare` |
| `update` | `check`, `install <app|josh>` (needs `--yes`), `commands` (prints git/gh update commands) | `updates::*`; the self-update swap refuses while the GUI runs |
| `log-commands` | `[--follow]` | the command log (below) |
| `help`, `schema`, `version`, `skill` | discovery (below) | |

### The command log from the CLI

Every CLI call builds a `CommandLog` and runs through `Runner` like the GUI. Two additions:
- `--log` prints each git/gh/josh command line to stderr as it runs (the same `display_command` text the panel shows).
- With `--json`, the envelope carries `commands: [{argv, exit, ms}]` so an agent can show the user exactly what ran.
- `git-eze log-commands` asks a running GUI for its in-memory log over the control channel (D3). No log file is
  written in v1: the log may contain branch names and messages, and a new on-disk record is the maintainer's call.

### Output and exit codes

- Human output by default (short, aligned, from `ui::strings`-style constants in `cli/strings.rs`); `--json`
  prints exactly one JSON object on stdout, nothing else; progress and `--log` go to stderr.
- Envelope: `{"schema": "git-eze.cli/1", "command": "branch.create", "ok": true, "data": {...}, "commands": [...]}`
  or `{"ok": false, "error": {"code": "not_a_repo", "message": "...", "stderr": "...", "hint": "..."}}`.
  `data` shapes are Rust structs with `serde::Serialize` in `cli/output.rs` (never the internal types directly, so
  an internal rename does not break the schema). Adding a field is compatible; renaming or removing one bumps the
  schema to `/2`.
- Exit codes: `0` ok; `1` git/gh/josh refused (its stderr is in `error.stderr`); `2` usage error; `3` needs
  confirmation (destructive without `--yes`); `4` not found (repo, branch, tab); `5` precondition (dirty tree,
  operation in progress, refused undo past a push); `6` tool missing (git, gh, josh); `7` GUI not running (for
  commands that need it); `8` conflict stop (merge/rebase paused). Listed in `schema`.

### Safety

- Destructive commands (the same list as `rulebook/git-integration.md` "Destructive actions confirm") exit `3` and
  print what would be lost unless `--yes` is given. `--dry-run` on every write prints the argument vectors and the
  loss summary and runs nothing. Unmerged branch delete needs `--yes` and `--force`, mirroring the GUI's second
  confirm. Force push is `--force-with-lease` only, as in the GUI.
- **Idempotent where it can be**: `repo pin` on a pinned repo, `settings set` to the current value, `branch create`
  when the branch already points at that commit, `stage` of a staged file all succeed with `"changed": false`.
  Creating something that exists differently is error `5`, never an overwrite.
- User text goes in as arguments or files (`commit --file`, `-m` written to a temp file and passed with `-F`);
  paths after `--`. `--repo` is canonicalised and must be a git toplevel (`git rev-parse --show-toplevel`).
- Reads use `Mode::Background`; writes `Mode::User` with `GIT_TERMINAL_PROMPT=0` unless `--interactive-auth` is
  given (so an agent never hangs on a credential prompt; a person at a terminal can opt in).
- Settings writes from the CLI go through the same `Settings` save (write-then-rename) and never write a credential:
  `account use` stores a login and a gh config folder, exactly as `RepoPrefs::gh_account` does now.
- Tests and agent runs set `GIT_EZE_CONFIG_DIR`, `GIT_EZE_CACHE_DIR`, `GIT_EZE_DATA_DIR` as today; the CLI honours
  them, and `settings path` prints which folder it is using so a leak is visible.

### Talking to a running GUI (D3)

Two layers, so the CLI works with or without the GUI:

1. **Settings file + watcher (always)**: the GUI adds a `notify` watch on `settings.toml` (the crate is already
   used for repositories). On a change it reloads, merges (the file wins for keys whose value differs from what the
   GUI last saved, so a CLI write is not clobbered by a stale in-memory copy) and re-applies through the same path as
   `update_settings`. This alone makes `settings set`, `theme set`, `repo pin` live. It also fixes today's latent bug
   (an outside edit is overwritten by the next GUI save).
2. **Control channel (for window and tab commands)**: the GUI listens on a per-user local socket:
   - Windows: a named pipe `\\.\pipe\git-eze-<sid-hash>-<version>`, created with a security descriptor granting
     only the current user's SID (and `FILE_FLAG_FIRST_PIPE_INSTANCE` so another process cannot squat the name).
   - Unix: a domain socket in `$XDG_RUNTIME_DIR/git-eze/` (Linux; mode 0700 dir, 0600 socket) or the per-user
     `data_dir()/run/` (macOS), never `/tmp`. The server checks the peer's uid (`SO_PEERCRED` / `getpeereid`).
   - **Token**: at start the GUI writes 32 random bytes to `data_dir()/control.json` (mode 0600, with the socket
     name, pid and protocol version) and every request carries it. Defence in depth against a same-user process
     that guessed the name but cannot read the user's files; it is not a credential to anything outside the app and
     is rotated every start.
   - **Protocol**: newline-delimited JSON, `{"v":1,"token":"...","id":1,"cmd":"tab.open","args":{...}}` ->
     `{"id":1,"ok":true,"data":{...}}`. A version mismatch is answered with the server's version and the CLI says to
     restart one side. Requests are a closed enum (`ControlRequest`) parsed with serde: unknown commands are
     refused, there is no "run this git command" request, and paths are canonicalised and must be git repositories.
   - The server runs on a background thread and hands each request to the GPUI main thread (`cx.spawn` over a
     channel, as the repository watcher does); no blocking work on the UI thread.
   - **Single instance**: `git-eze <path>` when a GUI is already running sends `repo.open` and exits, instead of a
     second process with its own state (today two processes can fight over `settings.toml` and `session.toml`).
     This is a behaviour change, so it is in D3.
   - **Security analysis**: no TCP or network listener at all; the endpoint is reachable only on this machine; the
     OS ACL / file mode and peer-uid check stop other users; the token stops a same-user process that cannot read
     the data dir; requests can only do what the GUI's own menus do, and destructive ones are not exposed over the
     channel in v1 (the CLI runs git writes itself; the GUI just refreshes via its repository watcher, which already
     picks up outside changes). Threats that remain: any process running as the user can already run `git` and edit
     the settings file, so the channel adds no power such a process lacks.

### Discovery and one source of truth

- **The command table** (`cli/table.rs`) is the single list of CLI commands. `clap`'s tree is built from it (or
  checked against it by a test), and `help --json` / `schema` print it with each command's arguments (from clap),
  output schema name, `destructive`, `needs_repo`, `needs_gui`, and exit codes.
- **Keymap link**: `ui::keymap::Command` gains `id: &'static str` (a stable kebab-case name, e.g. `stage-all`,
  `toggle-theme`) and `cli: Cli`, where `Cli::Command("stage --all")` names the CLI equivalent and
  `Cli::UiOnly("selection")` marks pure view navigation with its reason. **A test fails** when a keymap command has
  no `id`, when two share one, when a `Cli::Command` names a verb missing from the CLI table, or when a new keymap
  entry has neither. The palette can then show the CLI equivalent in its tooltip (offered, not in v1 unasked).
- **Glossary**: CLI group names are glossary words; a test reads `GLOSSARY.md`'s first column and checks every
  group name appears (so a new group forces a glossary row).
- `git-eze help <group>` for humans; `git-eze help --json` and `git-eze schema [--command <id>]` for agents;
  `git-eze version --json` gives app version, CLI schema version, control protocol version, and git/gh/josh
  versions found.
- Errors say what to do next (`"hint": "run git-eze repo open <path> or pass --repo"`), never just a code.

### The Claude Code plugin (D2)

Layout (in this repo under `plugin/`, recommended in D2):

```
plugin/
  .claude-plugin/marketplace.json   {"name": "git-eze", "owner": {...}, "plugins": [{"name": "git-eze", "source": "./git-eze"}]}
  git-eze/
    .claude-plugin/plugin.json      {"name": "git-eze", "version": "<app version>", "description": ..., "license": "MIT"}
    skills/git-eze/SKILL.md        generated (see below); never edited by hand
    skills/git-eze/reference.md    generated command reference (groups, verbs, flags, JSON shapes, exit codes)
```

**Install path (D2: from this repo, not published).** Claude Code installs a plugin only from a marketplace, and
"a plugin marketplace is a directory or repository with a `.claude-plugin/marketplace.json` file"; registering one
is local to the user's own settings and is not publishing. Publishing means submitting to Anthropic's directory,
which this plan never does (https://code.claude.com/docs/en/plugin-marketplaces, "Create a marketplace" and its
note "Offering a plugin to everyone: submit it to Anthropic's directory", read 2026-12-15). So the repo root gets
one small `.claude-plugin/marketplace.json` (`"name": "git-eze"`, one entry, `"source": "./plugin/git-eze"`; the
`plugin/.claude-plugin/marketplace.json` in the layout above moves to the root, since `.claude-plugin/` must sit at
the marketplace root and relative sources may not use `..`). It is a private install source only: reachable by
people who can already read the private repo, through their own git credentials (Claude Code "relies on whatever
credentials that machine already holds", https://code.claude.com/docs/en/plugins/host-marketplace.md, "Grant
access to a private marketplace", read 2026-12-15).

```
gh auth login && gh auth setup-git      # once; the repo is private
claude plugin marketplace add Rix-Group/Git-eze
claude plugin install git-eze@git-eze
```

From a checkout instead (no clone by Claude Code; edits load at the next session or `/reload-plugins`):
`claude plugin marketplace add C:/repos/Git-eze` then the same install; for development, `claude --plugin-dir
plugin/git-eze` (same docs, "Test an edit to a plugin" and "Develop without a marketplace").

Fallback: `git-eze-cli skill install` writes the skill for the installed binary into `~/.claude/skills/git-eze/`
(after saying where, and only when asked), for a machine without git access to the repo.

**The skill** (`SKILL.md`, ~5 KB, with `reference.md` loaded on demand):
- `description`: "Use when the user asks to change Git-eze's settings, theme, pinned or recent repositories,
  accounts, windows or tabs, or to have Git-eze perform a git or GitHub action (stage, commit, branch, stash,
  undo, pull request...) through its CLI, or asks what Git-eze can do from the command line."
- Finding the binary: `git-eze-cli` on `PATH`, else the platform's install folder (listed), else ask; then `git-eze
  version --json` and compare `cli_schema` with the skill's (a mismatch says to run `git-eze skill print` instead).
- Always `--json`; read `ok`, `error.code`, `error.hint`; show the user the `commands` that ran.
- Safety: never a destructive command unless the user asked for that exact effect; run it with `--dry-run` first and
  show what would be lost; then `--yes`. Never `--interactive-auth`. Never edit `settings.toml` by hand; use
  `settings set`. Never read or print a token. For an agent session, set `GIT_EZE_CONFIG_DIR` etc. to scratch
  folders unless the user asked to change their real settings.
- Examples: change theme; pin a repo; open a repo in the running app; stage and commit with a message file; undo with
  dry-run; list PRs waiting for review.

**Staying in step**:
- `SKILL.md` and `reference.md` are generated by `git-eze skill render <dir>` from the command table and a template
  (`src/cli/skill_template.md`). A test renders into a temp folder and fails if `plugin/git-eze/skills/` differs
  (the "regenerate" command is in the failure message).
- `git-eze skill print` prints the skill for the installed binary, so a stale plugin can always defer to the binary.
  The skill tells Claude to do so when versions differ.
- `plugin.json`'s `version` is the app's `Cargo.toml` version; a test fails when they differ, and the release
  workflow bumps both. Users therefore get a new skill exactly when a new app version is released.
- CI runs `claude plugin validate --strict plugin/git-eze` and on the marketplace, if the runner can install Claude
  Code; otherwise a Rust test checks the manifest's required fields and that every path exists (weaker, recorded).

## Phases

Progress (2026-12-16), commits on `phase/22a-cli`:
- Step 0, editor safety: done (`7d51031`). A save over a file changed on disk asks Overwrite / Reload / Cancel; a
  clean editor reloads by itself. Unit tests; the dialog was not looked at in a running window (see below).
- Phase 1: done (`191717f`). Library + `git-eze` + `git-eze-cli`; `version`, `help`, `schema`, `settings`, `theme`,
  `repo`; envelope `git-eze.cli/1`; exit codes; settings watcher and three-way merge in the app. clap 4.6.10 vetted.
  Verified: gates on Windows MSVC; `tests/cli.rs` against the built binary; PowerShell `$LASTEXITCODE` and a pipe
  into `ConvertFrom-Json`; the app run with throwaway folders while `theme set` changed `settings.toml`, and the
  app did not overwrite it. Not verified: a screenshot of the theme changing (this session's desktop could not be
  captured: `CopyFromScreen` failed and `PrintWindow` gives black for GPUI's swap chain).
- Phase 2: done (`4b7d3c4`). status, log, diff, stage, unstage, discard, commit, branch, checkout, tag, remote,
  stash, undo, redo, fetch, pull, push. `--dry-run` is `Runner::dry_run` (writes recorded, not run).
- Phase 3: done. Git half `f0d5f42` (merge, rebase, cherry-pick, revert, reset, drop, continue / skip / abort,
  worktree, file-history); the rest `f7ab09c`: conflict, submodule, lfs, folder-view (tests on `FakeJosh`), pr /
  issue (tests on `FakeGh`, never GitHub), search, blame, compare, update, `rebase REV -i --todo FILE`.
  Verified: gates on Windows MSVC; `tests/cli.rs` (conflict take/resolve/unresolve, interactive rebase with a drop
  and a reword, search/blame/compare, LFS either installed or exit 6). Not verified: `update install` for real
  (it downloads a release; only its refusals are tested), `pr create` against GitHub (fake only).
- Phase 4: done (`6e99346`). `src/control/` (protocol, client, endpoint: Windows named pipe with a current-user-only
  DACL, `PIPE_REJECT_REMOTE_CLIENTS`, first instance claimed; Unix socket, 0700 dir, 0600, peer uid), token in
  `control.json`, `ui::remote` runs requests on the main thread; `window`, `tab`, `repo open`, `log-commands`;
  single instance (`git-eze <path>` hands over). D6 and D7 below (recommended options built). Verified: protocol
  tests (bad token, version, unknown command), the pipe DACL test, a headless server driven by the built CLI, the
  debug app with throwaway folders (window list, theme set, repo open, tab move, hand-over; settings.toml showed
  `theme = "light"`). The Unix endpoint was type-checked and clippy-clean for x86_64-linux in a scratch crate,
  not run. Not verified: screenshots (the desktop could not be captured again: `CopyFromScreen` "handle is
  invalid"). `log-commands --follow` was built later on `next/0.1.2`: the command line asks the app every
  400 ms and prints each tab's entries it has not shown (`cli::control::fresh`, entries carry their `index`), JSON
  lines with `--json`, until interrupted or the app stops (exit 7).
- Phase 5: done (`84bf431`). `id` on every keymap command (`src/ui/keymap_ids.txt` holds the stable list),
  `keymap::cli` (`Cli::Command` / `Cli::UiOnly`), the drift tests, the glossary test. The deliberately unmapped
  case was seen failing ("switch-account names `account use`, not a CLI command") before the `account` group
  (list, get, use), which phase 1 had not built, was added.
- Phase 6: done (`0123045`). `skill print|path|render|install`, template, `plugin/git-eze/`, root
  `.claude-plugin/marketplace.json`; tests: rendered skill equals the committed one, plugin version equals the
  app's, manifests hold. Verified: `claude plugin validate --strict` on both (Claude Code 2.1.346); marketplace add
  of the checkout and install into a scratch `CLAUDE_CONFIG_DIR` (Skills (1) git-eze); `skill install` there. Not
  verified: install from the pushed GitHub branch, a Claude session switching the theme (screenshot), CI running
  `claude plugin validate` (the runner has no Claude Code; the Rust manifest test stands in, made a full check of
  the documented manifest and marketplace fields on `next/0.1.2`, `cli::skill` tests, recorded in `rulebook/cli.md`).
- Phase 7: done (`8a64a8f`). README sections, AGENTS.md non-negotiable and code map rows, `git-eze-cli` repo skill,
  RELEASING.md version step; rulebook amendments landed with their phases (`rulebook/cli.md`, `ui.md`,
  `network-and-privacy.md`, `dependencies.md`). Not applied: the `project-and-stack.md` CI line (no CI step).

Each phase is its own branch and PR into `develop`. Gate for all: fmt, clippy (`-D warnings`), tests green.

1. **CLI skeleton and discovery.** `cli::main`, clap vetted and added,
   `cli/table.rs`, envelope, exit codes, `version`, `help --json`, `schema`, `settings list|get|set|reset|path`,
   `theme`, `repo list|pin|unpin|forget|info`, the `git-eze-cli` console binary (D1, answered), and **the fix for
   the app never re-reading `settings.toml`**: the GUI watches the file and re-applies outside changes, merging so a
   CLI write is not clobbered by the GUI's next save (D3; here rather than phase 4 because this phase's
   `settings set` is the first outside writer). Proof: a test that a GUI save after an outside edit keeps the edit; integration tests run the
   built binary (`env!("CARGO_BIN_EXE_git-eze-cli")`) against a temp `GIT_EZE_CONFIG_DIR`: every `--json` output
   parses and matches a snapshot; unknown key is exit 2; `settings set` round-trips through `Settings::load_from`;
   `schema` lists every table entry. Manual: run in PowerShell and Git Bash on Windows, a pipe (`| jq`) works, the
   exit code reaches `$LASTEXITCODE`.
2. **Read and everyday write commands.** `status`, `log`, `diff`, `stage`, `unstage`, `discard`, `commit`, `branch`,
   `checkout`, `tag`, `remote`, `stash`, `undo`/`redo`, `fetch`/`pull`/`push`; move any non-UI halves of
   `ui::workspace` flows into `git::*` so both front ends call one function. Proof: temp-repo tests
   (`git::repo::testutil`) per command, including `--dry-run` running nothing (the repo's reflog and index
   unchanged), destructive without `--yes` exiting 3, idempotent repeats returning `changed: false`, a push to a
   local bare remote, undo refusing past a push.
3. **History, conflicts, worktrees, LFS, folder views, GitHub, updates.** The remaining groups. Proof: temp-repo
   tests for merge/rebase stops (exit 8) and `continue`/`abort`; conflict take/resolve; worktree add/remove; LFS
   through a fake when `git lfs` is absent; josh through `josh::fake::FakeJosh`; `pr`/`issue` through
   `github::fake::FakeGh` (no real GitHub call); `update check` through a fake gh.
4. **Live GUI link** (D3, answered: fully). The control channel (the settings watcher landed in phase 1), `window`/`tab` groups,
   `repo open`, `log-commands`, single instance. Proof: protocol unit tests (parse, version mismatch, bad token,
   unknown command refused); an integration test starting the server half headless (no window) and driving it from
   the client; a test that the socket/pipe refuses a wrong token; on Windows a test that the pipe's DACL holds only
   the current SID; manual: change theme and open a repo from a terminal while the app runs, screenshots of the
   window before and after, with throwaway data dirs.
5. **Keymap link.** `id` and `cli` on every `ui::keymap::Command`; the drift tests; glossary check. Proof: the tests,
   and a deliberately unmapped command failing them (shown in the PR).
6. **The plugin** (D2, answered: installed from this repo, never published). `git-eze-cli skill
   render|print|path|install`, the template, `plugin/git-eze/`, the root `.claude-plugin/marketplace.json` as the
   private install source, version test, generated-files test, CI validation. Proof also covers the checkout install
   (`claude plugin marketplace add <checkout>`) and `skill install` into a scratch `HOME`. Proof: `claude plugin validate --strict` passes locally; a fresh
   `claude plugin marketplace add` of the pushed branch (`#plan/...` ref) and `install` on the maintainer's machine;
   a session where Claude, asked "switch Git-eze to light theme", finds the binary, runs `theme set light --json`,
   and the open window changes (screenshot); asked to "throw away my changes to a.txt", it runs `--dry-run` first.
7. **Docs and rules.** README section, the rule amendments below applied (after the maintainer approves the wording),
   `GLOSSARY.md` rows, `git-eze-cli` skill for repo agents (how to add a command: table, clap, output struct,
   test, regenerate the skill).

## Rules to amend (proposed wording only; not applied)

- `AGENTS.md`, code map, new rows:
  "`src/cli/` | The command line: `table.rs` (every CLI command, the one source for help, schema and the skill),
  `args.rs`, `output.rs` (the `--json` envelope, schema `git-eze.cli/N`), `groups/` (thin: parse, call the same
  typed function the GUI calls, print). Never imports `gpui_kit`."
  "`src/control/` | The GUI's local control channel: per-user named pipe or Unix socket, token in the data dir,
  closed request enum."
  "`plugin/` | The Claude Code plugin `git-eze`; its skill files are generated by `git-eze skill render`."
- `AGENTS.md`, Non-negotiables, add: "**One implementation, two front ends.** A CLI command calls the same typed
  function the GUI calls; logic written in `src/cli` or `src/ui` that the other needs moves down into `src/git`,
  `src/github`, `src/josh`, `src/updates` or `src/app`."
- `rulebook/ui.md`, Keyboard bullet, append: "Each command also has a stable `id` and either its CLI equivalent or
  `UiOnly` with a reason; a test refuses one with neither."
- New `rulebook/cli.md`: the envelope and schema versioning rule (add fields freely; rename or remove only with a
  schema bump); exit codes; destructive commands need `--yes` and offer `--dry-run`; never a prompt (a missing
  choice is a usage error); `GIT_TERMINAL_PROMPT=0` unless `--interactive-auth`; the skill is regenerated in the
  same commit as any table change; the plugin version equals the app version.
- `rulebook/network-and-privacy.md`, add: "**The control channel is local only**: a per-user named pipe or Unix
  socket, never a TCP port; requests carry a per-start token from the data dir; it can do only what the GUI's menus
  do and exposes no destructive action in v1."
- `rulebook/dependencies.md`: "No network crate but `ureq`" stays true; add `clap` (and the IPC crate if chosen) to
  the vetted list with their licence.
- `rulebook/project-and-stack.md`, gates: "CI also runs `claude plugin validate --strict plugin/git-eze` when the
  runner has Claude Code (phase 6)."

## Maintainer decisions

### D6. How should the command line reach the running app on each operating system?

status: answered

**Evidence:** The plan left the choice to phase 4 (Crates). `windows-sys` 0.61.2, `libc` 0.2.191 and `getrandom`
0.3.4 are already in `Cargo.lock` through gpui (none yanked, all MIT OR Apache-2.0, crates.io API 2026-12-16);
`interprocess` is not, and its licence field changed between releases.

- **A. Our own small endpoint over crates already in the tree (recommended).** Example: `src/control/endpoint.rs`,
  about 350 lines, with a test that reads the pipe's DACL back. Drawback: the Unix half is ours to keep correct and
  was only type-checked here (CI's Linux job compiles it).
- **B. The `interprocess` crate.** Example: one listener type for both. Drawback: a new dependency tree to vet and
  follow, and the DACL and peer-uid checks still need our own code.

**Recommendation:** A, because it adds no new code from outside and the security checks are ours either way.

**Answer:** A, our own small endpoint (maintainer, 2026-12-16).

### D7. What should a second start of the app with no folder do when one is already running?

status: answered

**Evidence:** Single instance (D3) says `git-eze <path>` sends `repo.open`; it does not say what a bare start (Start
menu, desktop shortcut) does. Built in `src/main.rs` `hand_over`.

- **A. The running app opens a new window (recommended).** Example: clicking the shortcut again gives a second
  window of the same app, sharing settings. Drawback: someone who only wanted to bring it forward gets a window.
- **B. The running app comes to the front, no new window.** Example: the shortcut acts like switching to it.
  Drawback: no way to get a second window from the shortcut.

**Recommendation:** A, because it matches "New window" in the app's own menu and loses nothing.

**Answer:** A, a new window (maintainer, 2026-12-16).

### D5. Should the Windows installer put `git-eze-cli` on the PATH?

status: answered

**Evidence:** The `.msi` now installs `git-eze-cli.exe` beside `git-eze.exe` (`packaging/windows/git-eze.wxs`),
but adds nothing to PATH. It is built on Linux by `wixl`, whose support for the `Environment` element has not been
checked. The plugin's skill can look in the install folder (`%LOCALAPPDATA%\Programs\Git-eze` style) instead.

- **A. No PATH change; the skill and `git-eze --help` name the folder (recommended).** Example: an agent runs
  `"<install folder>\git-eze-cli.exe" theme get --json`. Drawback: a person must type the full path or add it
  themselves.
- **B. The installer adds the folder to the user's PATH.** Example: `git-eze-cli status` works in any new
  terminal. Drawback: needs `wixl` support checked (or a different packager) and a clean uninstall test.

**Recommendation:** A, because it ships now and B can follow without changing any command.

**Answer:** "Check if we can have it as an option, and enable by default." (maintainer, 2026-12-16): the installer offers "Add git-eze-cli to PATH", ticked by default; needs wixl's Environment support checked (or another packager) and an uninstall test.


### D1. Should the command line be the same `git-eze` program or a separate one?

status: answered

**Evidence:** Release builds on Windows are marked as windowed programs (`src/main.rs:3`,
`windows_subsystem = "windows"`), so text they print does not appear in the terminal that ran them and the terminal
does not wait for them to finish; an agent would see no output and no exit code. The binary already runs headless
for one job (`git-eze --sequence-editor`, `git::rebase::helper_main`), so a subcommand dispatch at the top of
`main` is easy everywhere else.

- **A. One package, two programs: `git-eze` (the app) and `git-eze-cli` (the command line), sharing all code
  (recommended).** Example: in PowerShell `git-eze-cli theme set light --json` prints a result and sets
  `$LASTEXITCODE`; `git-eze theme set light` also works (it hands over to `git-eze-cli`); double-clicking
  `git-eze` opens the window as today. Drawback: two files to install and put on `PATH`; the installers and release
  archives change.
- **B. One program, `git-eze <subcommand>`, that attaches to the parent console on Windows.** Example:
  `git-eze status` prints in the terminal. Drawback: on Windows the prompt returns before the program finishes,
  output interleaves with the next prompt, and exit codes are lost to the shell, so agents cannot rely on it there.
- **C. One program built as a console program on Windows.** Example: `git-eze status` works everywhere. Drawback:
  starting the app from the Start menu or a shortcut flashes a black console window behind it (or needs a launcher
  trick), which the app does not do today.

**Recommendation:** A, because it is the only shape where Windows terminals get output and exit codes without the
app gaining a console window.

**Answer:** A, "Two programs, shared code": `git-eze` (the app) and `git-eze-cli` (maintainer, 2026-12-15).

### D2. Where should the Claude Code plugin live?

status: answered

**Evidence:** A marketplace is any git repo with `.claude-plugin/marketplace.json`; a private one is reached with the
user's own git credentials (`gh auth login` then `gh auth setup-git`), with no token in the plugin
(https://code.claude.com/docs/en/plugins/host-marketplace.md, read 2026-12-15). The skill's command list must match
the installed CLI (this plan, "Staying in step").

- **A. In this repo, under `plugin/`, with a small marketplace file at the root (recommended).** Example: `claude
  plugin marketplace add Rix-Group/Git-eze` then `claude plugin install git-eze@git-eze`; a PR that adds a
  command also regenerates the skill, and one test checks both. Drawback: Claude Code clones the whole Git-eze
  repo to install the plugin (a few MB today), and anyone who can install it can read the app's source (already
  true for anyone who can download its releases through gh).
- **B. A separate repo, e.g. `Rix-Group/git-eze-plugin`.** Example: a tiny, fast clone; the plugin can be shared
  without sharing the app's source. Drawback: every CLI change needs a second PR in another repo, and the drift test
  cannot see both at once; versions drift unless a release job pushes to it.
- **C. No marketplace: the skill comes only from the binary (`git-eze skill install` writes it into
  `~/.claude/skills/git-eze/`).** Example: installing or updating the app updates the skill. Drawback: not a
  plugin as asked (no `claude plugin install`, no enable/disable in `/plugin`), and the app would write into
  Claude's folder.

**Recommendation:** A, because one PR then keeps the CLI and the skill that describes it in step.

**Answer:** "Install from this repo, but we're not going to publish it onto the marketplace." (maintainer,
2026-12-15). The plugin lives under `plugin/` in this repo and is installed straight from it; it is never submitted
to Anthropic's directory or listed in any public catalog. How that install works: "Install path" under the plugin
design. `git-eze-cli skill install` (option C) stays as a fallback.

### D3. In the first version, should command-line changes show up live in open Git-eze windows?

status: answered

**Evidence:** Today the app never re-reads `settings.toml` after start (`ui::app_state::update_settings` only
writes), so a change made from outside is lost at the app's next save. Window and tab commands can only work by
asking the running app. Running `git-eze <path>` while the app is open starts a second app today.

- **A. Yes: settings file watched, plus a local control channel for windows and tabs, and a second launch hands its
  repo to the running app (recommended).** Example: `git-eze-cli theme set light` turns open windows light at
  once; `git-eze-cli tab open C:\repos\x` adds a tab to the front window; double-clicking a second shortcut focuses
  the existing app. Drawback: the most work (phase 4) and a new local endpoint to keep secure (analysis above).
- **B. Settings watcher only; no window or tab commands in v1.** Example: theme and pins change live; `tab open` does
  not exist yet; a second launch still opens a second app. Drawback: agents cannot open a repo in the user's
  window, which the request names ("open repo, focus tab").
- **C. Neither: the CLI edits files and the app picks them up at its next start.** Example: `theme set light` takes
  effect after restarting Git-eze. Drawback: surprising, and the running app overwrites the change when it next
  saves settings.

**Recommendation:** A, because "manage git-eze" from an agent mostly means the window the user is looking at, and
the watcher alone fixes a real overwrite bug.

**Answer:** A, yes fully: the settings watcher, the local control channel, window and tab commands, and the
single-instance handoff (maintainer, 2026-12-15). The overwrite bug (the app never re-reads `settings.toml`) is
fixed in phase 1, before the first CLI command writes that file.

### D4. Which command groups should the first release of the CLI include?

status: answered

**Evidence:** The request says "a CLI for everything"; the table above has about 35 groups. Settings, repos and the
everyday git actions reuse typed functions that already exist (`app::settings`, `git::ops`, `git::branch_ops`);
interactive rebase, folder views, GitHub and updates need more argument design and fakes (phase 3).

- **A. Everything in the table, delivered over phases 1 to 4, released together (recommended).** Example: the first
  release can stage, commit, rebase, open a folder view and list PRs from the terminal. Drawback: the first release
  comes later (all of phases 1 to 6).
- **B. Ship after phase 2: settings, repos, theme, status, staging, commit, branches, tags, remotes, stash,
  fetch/pull/push, undo/redo; the rest follows.** Example: an agent can change settings and do everyday git work in
  the first release; `pr list` says "not in this version". Drawback: the plugin's skill has a partial command list
  for a while, and "everything" waits.
- **C. App management only first (settings, theme, accounts, repos, windows, tabs); git actions later.** Example:
  `git-eze-cli theme set light` works; for git work the agent keeps using plain `git`. Drawback: the agent's git
  actions miss the app's safety (undo past a push refused, confirmations, the command log).

**Recommendation:** A, because the phases already land in order and the CLI's value to agents is the app's safer git
actions, not only its settings.

**Answer:** A, everything, released together (maintainer, 2026-12-15).

## Progress

- 2026-12-15: the maintainer answered D1 to D4 (all A; D2 as "install from this repo, not published"). Settings
  watcher moved to phase 1; the whole CLI ships in one release after phase 7 (D4).

- 2026-12-15: plan written (`plan/cli-and-plugin`). No code.
