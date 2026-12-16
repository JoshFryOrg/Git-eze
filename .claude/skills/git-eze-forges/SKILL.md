---
name: git-eze-forges
description: Use in Git-eze before changing src/forge/ (the Forge trait, a backend such as forge/github, plain git's NoForge, provider detection, per-host overrides, accounts per provider), before adding a provider backend (GitLab, Azure DevOps, Gitea), or when a view, CLI command or AI task needs change requests, checks or issues.
---

last-verified: 2026-12-16

# Providers (forges): the reasoning and how to add a backend

Rules: `rulebook/forges.md` (and `rulebook/git-integration.md` for Runner). Plan: `plans/forges.md` in the plans
repo. Words: `GLOSSARY.md` ("forge", "change request", "capabilities", "plain git").

## The shape

- `forge::Forge` is the one interface views, the CLI and AI use. `forge::Target` holds what reaching one provider
  repository needs (kind, CLI path, folder, log, `owner/name`, account folder) and `open()`s the backend.
- `forge::ForgeKind` lists backends; `capabilities()` says what each does. The UI asks capabilities, never the kind
  (exception: a word to show, `ui::workspace::github::forge_name`).
- `forge::detect(url, overrides)` picks the backend from a remote URL; `Settings::forge_hosts` overrides per host.
  `RepoState::forge` is origin's, `RepoState::remote_forges` every remote's.
- Plain git (`ForgeKind::Plain`, `NoForge`) runs nothing and declares nothing. The refresh skips it entirely.
- Neutral types (`forge::types`) are own structs; each backend's `model.rs` keeps its CLI-shaped serde structs and
  `From` impls into them (`github::model::neutral` converts a list). GitHub's `statusCheckRollup` becomes one
  `checks_state` on the list.

## Adding a backend (e.g. GitLab through `glab`)

1. Check on the web which of the CLI's commands have machine output (`--output json`, `-F json`). A command without
   it is not used; its feature is off in the capabilities.
2. `src/forge/<name>/`: `args.rs` (argument vectors, pure, tested), `model.rs` (parsers into the neutral types, with
   recorded and trimmed fixtures in `fixtures/`), `mod.rs` (a struct holding a `Runner` built like
   `github::runner`: no prompts, no update notices, `NO_COLOR`), `fake` (a script CLI like `FakeGh`).
3. Add the variant to `ForgeKind` (with `key()`, `ALL`, `capabilities()`), the arms in `Target::open` and
   `Target::availability`, `known_host` (gitlab.com), `detect`'s path rule (GitLab allows nested groups),
   `accounts::config_env` / `minimum_permissions`, `Settings::forge_program`, and its name in `ui/strings.rs`.
4. Run `forge::fake::contract` against the new backend through its fake CLI (copy
   `github_through_its_fake_cli_keeps_the_contract`). The `every_backend_opens...` test covers `ALL`.
5. Glossary rows for the provider's own words; `rulebook/forges.md` if a rule changes.

## GitLab (`forge/gitlab`), the second backend

- glab's JSON is GitLab's REST objects: `iid` is the number, `opened` is open, `draft` (or old
  `work_in_progress`), a fork is `source_project_id != target_project_id`. The list has no approvals and
  usually no `head_pipeline`, so the list's checks are often `None`; the detail joins `mr view`, the approvals
  API and the commits API.
- `issue list` once used `-F` for something else (`--output-format`); always write the long `--output json`.
- Checks are the head pipeline's jobs; runs are the newest pipeline for the head commit. A re-run retries the
  pipeline's failed jobs (`pipelines/:id/retry`).
- `FakeGlab` answers `glab a b` with `a-b.json` and a `glab api --hostname h path` GET with
  `api-<last path segment>.json`. On Windows, Rust quotes an argument holding `%`, so compare calls loosely.
- glab keeps tokens in the system keyring keyed by host (`glab:<host>:token`, the default since glab's
  keyring-by-default change; `--use-keyring` before it), shared across `GLAB_CONFIG_DIR` folders. The app's
  sign-in passes `--insecure-storage` (retried without it on an older glab, which stores in the file anyway) so
  the token lives in the account folder's `config.yml`, and `availability_in` refuses an app folder whose file
  has no token for the host before running glab (`config_has_token`, pure). Sources: glab MR 3528 and
  `glab auth login` docs (checked 2026-12-16).
- Accounts: `gitlab::list_accounts` asks each folder x each host (`account_hosts`: gitlab.com plus overrides to
  `gitlab`); the switcher filters with `forge::accounts::for_host`.

## Traps

- `ForgeKind` serialises with explicit names (`github`, `plain`); `rename_all = "kebab-case"` alone would write
  `git-hub`.
- `forge::problem(kind, e)` dispatches per backend; add the new backend's arm (its CLI's "signed out" and
  "rate limit" phrases) and implement `Forge::problem`.
- The sign-in dialog asks `forge::signin` (token page, CLI found, paste, signed-in login) and the capabilities;
  GitHub's extra steps (git credential helper, `gh auth status` findings) stay GitHub's. A new backend adds an arm
  in each `forge::signin` function.
- App updates use `gh` directly (`src/updates/`), on purpose: they are the app's own releases.
