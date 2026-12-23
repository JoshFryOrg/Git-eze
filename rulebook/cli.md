# The command line

Written by agents and can be wrong: the maintainer is the authority. From the CLI plan (deleted once built; its answers are in
`decisions/cli-and-plugin.md`; D1 to D4 answered 2026-12-15). Code: `src/cli/`, `src/bin/git-eze-cli.rs`.

- **One implementation, two front ends.** A command calls the same typed function the app calls (`git::*`,
  `app::settings`, `github`, `josh`, `updates`), through the same `Runner`. Logic the command line needs that sits
  in `src/ui` moves down first. Reason: a command line that drifted from the app would tell an agent one thing works
  while the user sees another.
- **The command line runs on its own 8 MB thread** (`cli::main_threaded`, used by both programs): Windows gives
  the main thread 1 MB, and the whole command tree (`schema`, `help`) built inside the async executor overflowed
  it in a debug build (2026-12-17). Never call `cli::main` from a program's main thread.
- **Two programs** (D1): `git-eze-cli` is a console program everywhere; the app `git-eze` hands `git-eze <command>`
  to it (on Windows release builds by running `git-eze-cli.exe` beside it and passing on the exit code). Reason: a
  Windows GUI-subsystem program has no console, so a terminal sees neither its output nor its exit code. A folder
  named like a command still opens as a repository (`cli::is_cli_call`).
- **The table is the one list** (`cli::table::COMMANDS`): `help`, `schema` and the plugin's skill print it; a test
  fails when the clap tree and the table name different commands.
- **`--json` prints exactly one object on stdout**, the envelope `{schema, command, ok, data | error, commands}`;
  progress, `--log` and warnings go to stderr. Adding a field is compatible; renaming or removing one bumps the
  schema (`git-eze.cli/1` to `/2`). `data` is built for the command line, never an internal type serialised as is,
  so an internal rename does not break it.
- **Exit codes are stable** (`cli::exit`): 0 ok, 1 git/gh/josh refused, 2 usage, 3 needs `--yes`, 4 not found,
  5 precondition, 6 tool missing, 7 app not running, 8 stopped on conflicts. A code never changes meaning.
- **Destructive commands need `--yes`**; without it they exit 3 and say what would be lost (in `error` and
  `data`). Every write takes `--dry-run`, which changes nothing. Repeats are idempotent (`"changed": false`).
- **Never a prompt.** A missing choice is a usage error naming the flag. Writes run with `GIT_TERMINAL_PROMPT=0`
  and `GH_PROMPT_DISABLED=1` unless `--interactive-auth` (a credential helper still answers), so an agent never
  hangs on a password prompt.
- **`--dry-run` is the `Runner`'s** (`Runner::dry_run`): writes are recorded in `commands` with `"dry_run": true`
  and not run; reads still run. In plain output a dry run prints each recorded command to stderr.
- **The app's own checks are the command line's too**: staging a file with conflict markers stops (exit 5) unless
  `--yes`; undo refuses past a push (exit 5, `pushed`); an unmerged branch delete needs `--yes --force`; amend,
  `--no-verify` and `--force-with-lease` need `--yes`. A refusal that left conflicts is exit 8.
- **Settings are written only through `Settings::save_to`** (write then rename). The app watches the file and
  merges an outside change in (`settings::merge`, three-way, leaf by leaf, the file winning where it changed), and
  merges before its own save, so neither side clobbers the other.
- **Nothing stores a credential** (`account git-save` takes one on standard input, never as an argument, and hands
  it to the user's git); commands are argument vectors; tests use `tempfile` repos and throwaway
  `GIT_EZE_*_DIR` folders (`tests/cli.rs`).
- **GitHub commands run the user's `gh`** with the account the app shows for the repository
  (`github::accounts::shown_account`, D15), through `github::Gh`; origin not on GitHub is exit 5 `not_github`, gh
  missing exit 6, signed out exit 5 `signed_out`. Tests drive `groups::github::pr_with` / `issue_with` with
  `github::fake::FakeGh` and never reach GitHub.
- **josh and update downloads cannot be recorded by `Runner::dry_run`** (josh runs in app folders, downloads write
  files), so `folder-view open|update|write-back` and `update install` answer a dry run themselves and run nothing.
  `update install app` refuses while the app runs (`cli::control::app_running`); an archive update replaces
  `git-eze-cli` beside the app too (`updates::self_update`).
- **`rebase REV -i --todo FILE`** takes git's todo format (`parse_todo`), ids shortened or not; the todo must name
  every commit after the base once, `exec` lines are refused, reword and squash messages come from
  `--message ID=FILE`. Dropped or pushed commits need `--yes`. This program is the sequence editor, as the app is.
- **Window, tab, `repo open`, `workspace open` and `log-commands` go through the control channel** (`cli::control`, `control::client`)
  and need the running app (exit 7 `gui_not_running` without one; another protocol version is exit 5 `version`).
  Paths are sent as the repository's canonical top folder; the app refuses any other (`control::check`, every path
  of a `workspace-open` too). The app
  runs each request on its main thread from a polling task (`ui::remote`); its server threads only parse. `log-commands --follow` polls
  the same request (every 400 ms) rather than holding a stream open, so the protocol stays one answer per request.
- **One app per data folder** (single instance): `git-eze [<path>]` asks a running app to open the repository
  (or a new window) and exits (`main::hand_over`). A throwaway `GIT_EZE_DATA_DIR` is its own instance.
- **The skill is generated** (`cli::skill`): `plugin/git-eze/skills/git-eze/{SKILL.md,reference.md}` come from
  `src/cli/skill_template.md` and the table; regenerate them (`cargo run --bin git-eze-cli -- skill render
  plugin/git-eze/skills/git-eze`) in the same commit as any table, argument or template change (a test fails
  otherwise). `plugin.json`'s `version` equals `Cargo.toml`'s (a test); the marketplace entry carries none. The
  repo-root `.claude-plugin/marketplace.json` is a private install source, never published (D2);
  `claude plugin validate --strict .` and `plugin/git-eze` pass when run by hand. CI has no `claude` (installing
  it there is not done, and the workflows are the maintainer's to change), so the Rust test
  `the_manifests_follow_the_documented_schema` checks both manifests and the skill's frontmatter against the
  documented fields (code.claude.com plugins manifest and marketplace references, read 2026-12-16), stricter than
  the loader: an unknown key fails. Re-read those pages when Claude Code adds fields (2026-12-16).
- **AI commands send only with `--yes`** (`ai.*`, `decisions/ai-assist.md`): without it they stop with exit 3 and say
  exactly which files would be sent and which were held back (the command line's preview); `--dry-run` answers
  the same preview with exit 0. They resolve the profile with `ai::ready` (the app's switches, D1; folder policy,
  D4; cost only for API-key sign-ins, D6), never write anything (`ai commit-message` prints a message, it never
  commits), and are tested through `*_with` functions with `ai::fake::FakeClaude`. Codes: `claude_missing` (6),
  `signed_out`, `ai_off`, `nothing_staged` (5), `no_answer`, `rate_limited`, `timeout` (1), and for a hosted service
  `key_missing`, `key_refused`, `key_scope`. `ai key-set` reads the key from stdin, never an argument.
  `ai commit-split` prints a plan and commits nothing; `ai commit-split-apply` sends nothing and makes the plan's
  commits. The plan holds the branch, the commit, what was staged and the tree it was made from, so one made before
  any of them changed is refused (`plan_outdated`, 5), and an edited one goes through the same check as the app's (`bad_plan`, 2).
- **`flow run` needs `--yes`, and for a repository's flow the plan's name too** (`--plan`, from `flow plan`): the file can
  change between looking and running, and `--yes` alone would agree to whatever it holds by then. Exit 5
  `plan_changed` carries the plan as it is now. A flow that stopped is exit 1 (8 with conflicts) with each step's
  state in `data`.
