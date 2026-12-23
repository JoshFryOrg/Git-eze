---
name: git-eze-forges
description: Use in Git-eze before changing src/forge/ (the Forge trait, a backend such as forge/github, plain git's NoForge, provider detection, per-host overrides, accounts per provider), before adding a provider backend (GitLab, Azure DevOps, Gitea), or when a view, CLI command or AI task needs change requests, checks or issues.
---

last-verified: 2026-12-22

# Providers (forges): the reasoning and how to add a backend

Rules: `rulebook/forges.md` (and `rulebook/git-integration.md` for Runner). Plan: `plans/forges.md` in the plans
repo. Words: `GLOSSARY.md` ("forge", "change request", "capabilities", "plain git").

## The shape

- `forge::Forge` is the one interface views, the CLI and AI use. `forge::Target` holds what reaching one provider
  repository needs (kind, CLI path, folder, log, `owner/name`, account folder) and `open()`s the backend.
- `forge::ForgeKind` lists backends; `capabilities()` says what each does. The UI asks capabilities, never the kind
  (exception: a word to show, `ui::tab::github::forge_name`).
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
  sign-in leaves the token in the keyring (no `--insecure-storage`: plan D5, B until answered) and allows one
  account per host (`many_accounts_per_host: false`; the switcher shows `SwitcherEntry::AddOff`, greyed).
  `availability_in` refuses an app folder whose `config.yml` does not list the host before running glab
  (`config_has_host`, pure), so a fresh folder never borrows the keyring's token. The file-token code (option A)
  was removed, not kept behind a switch: it is in commit history (phase 24a). Sources: glab MR 3528 and
  `glab auth login` docs (checked 2026-12-16).
- Accounts: `gitlab::list_accounts` asks each folder x each host (`account_hosts`: gitlab.com plus overrides to
  `gitlab`); the switcher filters with `forge::accounts::for_host`.

## Starting a CI run (`forge::dispatch`, `github/dispatch.rs`, `gitlab/dispatch.rs`)

- GitHub: a workflow can be started when its file has `on: workflow_dispatch`, which no API says. `gh workflow list`
  gives the names, one `gh api graphql` reads the whole `.github/workflows` folder at the ref (one call, not one per
  workflow). Starting is `gh api .../dispatches --input <file>` with `return_run_details: true`, whose answer names
  the run; `gh workflow run` has no machine output. An older server answers with nothing: then no "Open the run".
  GitHub also needs the workflow on the default branch; when it is not, its own error is shown.
- GitLab: one pipeline per ref, so one `Workflow` with no name. Its API does not list what a pipeline asks for, so the
  CI file (`ci_config_path`, else `.gitlab-ci.yml`) is read at the ref: `spec: inputs` and the global `variables` that
  have a description. A CI file in another project or on another server is not read: the pipeline starts with none.
  Included files are not followed.
- `FakeGh::fail("api-repos/o/r/actions/workflows/11/dispatches", ..)` refuses a start; `FakeGlab` answers it as
  `api-pipeline` (the path comes before `-X`, or the fake cannot find it).

## Azure DevOps (`forge/azure`), through `az`

- `forge::detect` keeps `org/project/repo` (`azure::args::repo_path` reads `org/project/_git/repo`,
  `v3/org/project/repo` over SSH, and `<org>.visualstudio.com/[DefaultCollection/]project/_git/repo`);
  `args::AzRepo` gives the organisation URL (`org_url`) and the web pages (pull request, build, work item).
- Votes: 10/5 approve, -5 wait for author, -10 reject; `model::decision` turns them into the neutral word.
- `az devops invoke --area git --resource pullRequests|pullRequestThreads|pullRequestCommits` carries the JSON
  bodies (`model::create_body`, `comment_body`); sign-in is `az devops login --organization <url>` with the PAT on
  standard input; who is signed in comes from `--area Location --resource connectionData`.
- `FakeAz` answers `az a b c` with `a-b-c.json` and `az devops invoke ... --resource r` with `invoke-r.json`
  (so `boards-query---wiql`, `repos-show---repository`).
- Accounts are read per organisation of the open repositories (`forge::accounts::account_key`): the app reads
  them again when a repository on a new host or organisation opens (`app_state::accounts_unasked`).
- az's PAT storage (keyring per organisation, or `AZURE_DEVOPS_EXT_PAT`) may be shared across `AZURE_CONFIG_DIR`
  folders like glab's was: unverified, an open risk in the plan.

## Gitea and Forgejo (`forge/gitea`), through `tea`

- tea's list JSON is its table: an array of objects keyed by snake-cased column names, every value a string
  (`"index": "12"`); several names in one field are split on spaces or commas. `releases list` has no
  `--fields` and odd keys (`tag-_name`, `published _at`), read through serde aliases. A head `owner:branch` is a
  fork (an assumption: tea's docs do not say).
- No single-PR JSON: `change_request` finds the row in `pulls list --state all`. No default branch: refused,
  the caller names the base.
- The login is the saved tea login whose URL host is the remote's (`model::login_for`), read once per backend
  and passed as `--login`; accounts are tea configs under `XDG_CONFIG_HOME` folders.
- `FakeTea` answers `tea a b` with `a-b.json`.
- Descriptions, comments and review text are argv under the maintainer's explicit tea-only exception
  (2026-12-16), never credentials. PR create uses `--description`; comments use `comment`, reviews use
  `pulls approve` / `pulls reject`, with options before `--` and positional number/text afterwards. The
  upstream command source confirms these legacy aliases still work:
  https://gitea.com/gitea/tea/src/branch/main/cmd/pulls/approve.go,
  https://gitea.com/gitea/tea/src/branch/main/cmd/pulls/reject.go and
  https://gitea.com/gitea/tea/src/branch/main/cmd/comment.go (checked 2026-12-16). New tea also supports
  more stdin/file paths; the previous blanket statement that it cannot accept them was stale. The approved
  argv path remains compatible with the existing backend. Test multiline/leading-dash text as one argument.

## Traps

- `ForgeKind` serialises with explicit names (`github`, `plain`); `rename_all = "kebab-case"` alone would write
  `git-hub`.
- `forge::problem(kind, e)` dispatches per backend; add the new backend's arm (its CLI's "signed out" and
  "rate limit" phrases) and implement `Forge::problem`.
- The sign-in dialog asks `forge::signin` (token page, CLI found, paste, signed-in login) and the capabilities;
  GitHub's extra steps (git credential helper, `gh auth status` findings) stay GitHub's. A new backend adds an arm
  in each `forge::signin` function.
- A backend with `git_credentials` uses the saved git-login settings when signed out, not a provider token
  dialog. Bitbucket's normal and dry API operations get metadata-only command-log entries; never include an
  authorization header, body or server-supplied query string.
- App updates use `gh` directly (`src/updates/`), on purpose: they are the app's own releases.

## Bitbucket Cloud (`forge/bitbucket`)

The maintainer authorized direct HTTPS using a saved git credential (phase 6, 2026-12-16). Read the exception
in `rulebook/network-and-privacy.md` before changing this boundary. `Runner::credential` discards stderr
before logging; normal `run_with_input` is unsafe for credential-helper diagnostics. Fill once per HTTP
exchange, never cache the token, never include HTTP response text in an error, and never follow redirects.
The transport is injected in tests; no real provider calls are permitted.

Git applies the repo-local username (the existing Accounts Git login field) and falls back to its default
helper account. Cloud API tokens now accept Bearer authentication, so the git username need not be the
Atlassian email required by REST Basic authentication. Source:
https://support.atlassian.com/bitbucket-cloud/docs/using-api-tokens/ (checked 2026-12-16).
SSH remotes still use the HTTPS credential key for the API; they keep using SSH for ordinary git work.

API lists use `values` and optional absolute `next`; validate the latter before fetching another credential.
PR details join paged commits and diffstat. Check runs are commit statuses, with no numeric rerun id;
`check_reruns` stays false. Fetch a PR's source repository and branch, including forks: Cloud has no documented
`refs/pull-requests/N/from` contract. Construct the source HTTPS URL from encoded `full_name` segments,
never use a response's clone URL. Reviewers on create are account UUIDs, not display nicknames.
Native issues and wikis have been removed, so `issues` is false (official announcement:
https://community.atlassian.com/forums/Bitbucket-articles/Announcing-sunset-of-Bitbucket-Issues-and-Wikis/ba-p/3193882).
The PR API supports drafts and request-changes:
https://developer.atlassian.com/cloud/bitbucket/rest/api-group-pullrequests/ (checked 2026-12-16).

## Pictures in bodies and comments (D1)

A backend that can fetch its own attachments answers `Forge::owns_picture` (pure, from
`forge::pictures`) and `Forge::picture` (one `Mode::Background` read through its `Runner`); every other
backend keeps the defaults, so its pictures stay links. GitHub user attachments have no documented REST
endpoint: `gh api <full https address>` works because gh signs requests to its own hosts and follows the
redirect to the signed file (community tools such as gh-asset rely on the same; checked 2026-12-21). GitLab
writes uploads as relative `/uploads/<secret>/<file>`; the API path is
`projects/<url-encoded path>/uploads/<secret>/<file>` (GitLab 17.4+). Two traps: the kit's `TextView`
draws a pending picture as an empty box with no alt text, so `app::markdown::prepare_pictures` keeps a picture
a link until it is on disk and only then writes `[![alt](url)](url)`; and the cache key includes provider and
repository, since a GitLab upload's address is only unique within its project.
