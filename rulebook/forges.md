# Providers (forges)

Written by agents and can be wrong: the maintainer is the authority. Plan: `plans/forges.md` (Git-eze-plans).

- **Views, the command line and AI features talk to `forge::Forge` only**, never to a backend module
  (`forge::github::Gh`) directly. Reason: a second provider must not mean editing every view (maintainer,
  2026-12-15). A backend's own sign-in and account code may still be called by the account and sign-in views.
- **The UI asks `Capabilities`, never `ForgeKind`**, to decide what to show. Missing means hidden, or greyed with
  the reason. Reason: the UI must not grow a `match` per provider.
- **Each backend runs its provider's official CLI through `Runner`**: argument vectors, logged, `Mode::Background`
  for reads (never prompting), `Mode::User` for actions, user text as a file. The maintainer's tea-only
  exception (2026-12-16) allows PR descriptions, comments and review text as arguments, visible in the
  command log and to local process inspection. Tokens are excluded. Same rules as `rulebook/git-integration.md`.
- **The provider matrix is the test** `capabilities::tests::the_provider_matrix`: what each backend offers in the
  pull request and issue views. A capability change edits that table in the same change.
- **A box in a dialog is shown only where the backend sends what is typed in it.** The new pull request
  dialog asks `new_labels`, `new_assignees` and `new_reviewers`; a backend that cannot pass one keeps it off,
  and `capabilities::tests::new_change_request_fields_match_what_each_backend_sends` holds the table. Reason:
  reviewers typed on Gitea were dropped without a word (tea has no reviewers flag) (maintainer, 2026-12-21).
- **Machine output only.** A CLI command with no JSON (or other machine) output is not used; the feature is marked
  unsupported in that backend's capabilities instead.
- **Neutral types** live in `forge::types` as their own structs and use the glossary's words (change request, check
  run, release). Each backend parses its CLI's JSON into its own structs and converts them with `From`; a field it
  lacks stays empty. Fixed-set words (states, review decisions) use the constants in `forge::types::{state, review}`
  whatever the provider called them. Views never see a backend's own struct.
- **Errors are sorted per backend**: `Forge::problem` / `forge::problem(kind, e)` read that CLI's own phrases for
  "signed out" and "rate limited"; `forge::generic_problem` is the fallback.
- **Sign-in is per provider, behind capabilities**: `token_signin` and `browser_signin` say which ways the dialog
  offers; `forge::signin` gives the token page (the self-hosted host's own), the CLI check and the paste. The token
  goes to the provider's CLI on standard input and is wiped.
- **Starting a CI run by hand** (0.1.6 phase 18) follows `Capabilities::start_runs` (`Forge::workflows(ref)`, then
  `Forge::start_run`): GitHub and GitLab; Azure DevOps, Gitea, Bitbucket and plain git keep it off, and nothing shows.
  The values are checked in one place, `forge::dispatch::fill`, for the app, the command line and saved flows. One
  confirmation names the repository, the workflow, the branch or tag and every value; the command line needs `--yes`.
  Typed values go in a JSON file, never as arguments. The CI file is someone else's: it is read as text within limits
  (`dispatch::yaml`), and its words are shown through `app::unusual::plain`. **No test or agent starts a real run.**
- **A refused GitHub write names the permission it needs** (`permissions::refusal_of`, shown by `github::gh_error`).
  `gh api` does not say what was refused, so the command is read too.
- **Tests never reach a real provider**: fixtures and fake CLIs only (`forge::github::fake::FakeGh`).
- **App updates stay on GitHub** (`src/updates/` keeps using `gh` directly), whichever provider a repo uses.
- **Plain git is a first-class backend** (`ForgeKind::Plain`, `NoForge`): no remote, a folder or `file://`
  remote, or a git server with no provider. It runs no provider command, declares no capabilities, and every view
  works with it without an error or a "sign in" prompt (maintainer, D2 / F5, 2026-12-15).
- **The provider is chosen per remote from its URL host** (`forge::detect`); a backend that needs `owner/name` and
  cannot read one falls back to plain git rather than guessing.
- **GitLab runs through `glab`** (`forge::gitlab::Gl`): reads with `--output json` or `glab api` (REST JSON); free
  text through `glab api -F field=@file`; the host by `GITLAB_HOST` and `--hostname`, so a self-hosted server works
  once its host is overridden to `gitlab`. GitLab cannot "request changes" through glab: the UI hides that
  button through `request_changes: false`, while retaining approval (`reviews: true`).
- **Per-host overrides** live in `Settings::forge_hosts` (`[forge_hosts] "host" = "github" | "gitlab" | "plain"`), edited as
  text in Settings, Advanced, "Provider per host"; an override beats the known hosts. The Repository group shows
  each remote's provider ("Provider per remote"). Changing an override re-reads every open repo's forges.
- **Accounts per provider**: a backend's extra accounts live in `<data>/forge-accounts/<backend>/<n>`, passed by that
  CLI's config variable (`forge::accounts::config_env`). The old `gh-accounts/<n>` folders are moved once at the
  app's start and at every command line run except a dry run (both through `forge::accounts::migrate_at_start`),
  and saved choices are rewritten to follow. Each account carries its `ForgeKind`,
  and the switcher shows it. The minimum token permissions are one pure table per backend
  (`forge::accounts::minimum_permissions`).
- **The app never asks a CLI to keep a token in a file.** glab keeps tokens in the OS keyring keyed by host
  (`glab:<host>:token`), shared by every `GLAB_CONFIG_DIR`; so the app's GitLab sign-in leaves the token to the
  keyring (`glab auth login --stdin`, no `--insecure-storage`) and allows **one GitLab account per host**: the
  switcher's "Add account" is greyed with the reason once the host has one (`Capabilities::many_accounts_per_host`,
  `forge::accounts::add_refused`). A folder never signed in to the host is signed out without asking glab
  (`gitlab::folder_has_host`). Reason: a token file in the app's data bends "the app never stores a credential";
  the maintainer chose the keyring and one account per host in D5 (2026-12-16). GitHub (`gh`, keyring by default) and
  Azure DevOps (`az devops login`, its own store) are never passed a file-storage flag; tea takes no token from the
  app.
- **The account switcher and "needs sign-in" list the repository's own provider and host**
  (`Tab::repo_accounts`: GitHub's `gh_accounts`, else `forge_accounts` through `forge::accounts::for_host`).
  A saved account folder is handed only to the CLI it was made for (`forge::accounts::chosen_dir`).
- **Azure DevOps runs through `az`** (`forge::azure::Az`, needs its `azure-devops` extension): reads with
  `--output json` and `--detect false`; text a user typed is a JSON body sent by `az devops invoke --in-file`
  (`az repos pr create --description` takes the text as an argument, so it is not used). Checks are the pull
  request's policy evaluations; issues are open work items (`az boards query`, a fixed WIQL); "request changes" is
  the `wait-for-author` vote; a rebase merge, releases and re-runs are refused or off (no `az` machine command).
  Remotes keep `org/project/repo`; accounts and tokens are per organisation URL.
- **Gitea and Forgejo run through `tea`** (`forge::gitea::Tea`, one backend for both): reads are tea's
  `--output json` tables (every value a string). The maintainer permits descriptions, comments and review
  text as individual arguments (2026-12-16); positional text follows `--`, never a shell. Token sign-in
  remains off: the user runs `tea login add` in a terminal. Checks, runs, drafts and re-runs
  have no tea machine output: off in the capabilities.
- **The command line's `pr` and `issue` run through `forge::Target`** like the app, so every backend with change
  requests works there.
- **Review in the app (N3a) follows `Capabilities`**: approve shows with `reviews`; asking for changes also needs `request_changes`;
  comments on lines and suggested changes only with `inline_comments`, answers to a thread only with
  `review_replies` (`Forge::reply_review_comment`, given any comment of the thread). GitHub: `gh api`
  `repos/{repo}/pulls/{n}/comments`, answers to `.../comments/{root}/replies`. GitLab: `glab api` merge request
  `discussions` (a `DiffNote` thread positioned with the merge request's `diff_refs`, one line; the JSON body from
  `--input <file>`), answers to `discussions/{id}/notes`. Azure DevOps: `az devops invoke` `pullRequestThreads`
  (a `threadContext` on the right-hand file), answers through `pullRequestThreadComments`; comment ids are per
  thread, so `ReviewComment::id` is `thread << 16 | comment`. Gitea and Forgejo: `tea api` (tea 0.15 or later for
  `-d @file`): reviews and each review's comments, a new comment as a `COMMENT` review; **no answers**
  (`review_replies` false): Gitea's API has no way to answer one review comment. Bitbucket: off (not wired).
  Existing comments show in the pull request view (with Reply) and beside their new-version lines in the diff (a
  warning-coloured line number whose tooltip holds the comments; rows stay one height). A suggested change is a comment
  whose body holds a `suggestion` block (`forge::suggestion_body`, the form every provider turns into an apply
  button). The diff is our own diff view on `base...head`; a comment is made against the head commit, on the new
  side. Checks show on graph rows from the open change requests' heads and the checked-out commit's runs
  (`GithubState::checks_of`); a row whose branch already has a pull request badge shows them there only.
- **Notifications (N3b) cost no extra reads in steady state**: they come from comparing the open change requests
  read through `Forge` (`app::notify::changes`); only one of yours leaving the open list costs one more read (was it
  merged?). The first read says nothing. Reads run every `notify::POLL` (5 minutes, D3) while the app is open, and
  when a window gains focus if the last read is older than `notify::ON_FOCUS`; a rate limit pauses them like every
  read (`GithubState::rate_limited`). System notifications are off by default (`os_notifications`); their texts
  reach `powershell`, `osascript` or `notify-send` as arguments or environment values, never inside a script, and
  each run is logged through `Runner`.

- **Bitbucket Cloud uses the saved git login** (`forge::bitbucket`, maintainer exception, 2026-12-16):
  see `rulebook/network-and-privacy.md`. Only `bitbucket.org` remotes are recognized; Server/Data Center
  overrides are refused. Account selection uses the existing repository Git login field and git's local
  `credential.https://bitbucket.org.username`, also available for SSH remotes; a blank field uses git's
  default helper account. There is no app-managed Bitbucket account or token sign-in flow. PRs, drafts,
  comments, approve/request-changes, merge and commit-status checks are supported. Native issues have
  been removed from Cloud; releases and status re-runs are unsupported. Reads follow every `next` page,
  refusing unsafe links and repeated pages. Asynchronous merge acceptance reports pending processing,
  rather than claiming that the merge finished.
- **Conversations and issues in the app** (plan "pull request and issue views", 2026-12-18) follow
  `Capabilities::timeline` (`Forge::timeline`: comments and reviews, oldest first, as
  `TimelineItem`) and `Capabilities::issue_view` (`Forge::issue`, `issue_comment`,
  `set_issue_state`, `create_issue`, neutral `IssueDetail` / `NewIssue`). A backend without them
  keeps the trait's defaults (an empty conversation; issue calls refused with
  `forge::unsupported`), and the UI opens its issues in the browser. GitHub: `gh pr view --json
  comments,reviews` (hidden comments and pending reviews left out, a wordless COMMENTED review too),
  `gh issue view --json`, `gh issue comment --body-file`, `gh issue close|reopen`, `gh issue create
  --body-file`. The command line has `pr timeline` and `issue view|comment|close|reopen|create`.
  GitLab: `glab api` `.../merge_requests/{iid}/notes` and `.../issues/{iid}/notes` (`--paginate`;
  system notes and `DiffNote`s left out, sorted oldest first by the parser), `.../issues/{iid}`
  (GET, PUT `state_event=close|reopen`), new comments and issues with every typed text from a file
  (`-F body=@`, `-F title=@`, `-F description=@`). Gitea and Forgejo: `tea api`
  `repos/{o}/{r}/issues/{n}/comments` plus `.../pulls/{n}/reviews` (pending reviews left out, merged
  oldest first), `.../issues/{n}` (GET, PATCH `{"state"}` from a JSON file), `POST .../issues` from
  a JSON file, comments through `tea comment` (the tea exception for typed text). Azure DevOps: off,
  because a pull request's threads and a work item's comments are two separate `az devops invoke`
  areas with their own shapes and no fake yet; a later change wires them behind the flags (agent's
  choice, 2026-12-18, to confirm). Bitbucket: off, because its comments need the same paged,
  credential-carrying exchange as the rest of its API and its issue tracker is often turned off per
  repository; it stays in the browser until that is built.
- **Forking adds a remote and touches none** (`Forge::fork`, GitHub only): the API through `gh api`, never
  `gh repo fork`, which renames the user's `origin` to `upstream` and prints words instead of data. The app then adds
  the fork as a remote named after its owner, by ssh when origin goes by ssh.
