# Providers beyond GitHub (forges)

status: in progress (2026-12-16). F0, F5, F1, F2, F4 and F3 (GitLab) built on branch `phase/24a-forge` (pushed);
F6 and F7 not started; F8 waits on D3. D3 and D4 open.
branch: `plan/forges-and-next` holds this plan. Building it means one branch per phase, `phase/16<letter>-forge-<name>`.
Order (D1, answered): the CLI plan and the AI plan are built first; then F0 moves their GitHub calls behind
`Forge`. Every provider is wanted (D2): GitLab, Azure DevOps, Gitea/Forgejo and Bitbucket, plus plain git and local git.
supersedes: nothing. It builds on `plans/rustygit.md`: Runner/CommandLog, D15 accounts per repo, the token sign-in
flow (phase 15b) and its minimum-permission table.

## Why (the maintainer's direction)

> "what architecture decisions and changes do we need to make so it's easier to add other cloud providers, not just
> gh." (maintainer, 2026-12-15)

Today the UI calls `src/github/` (which runs `gh`) directly, so a second provider would mean editing every view that
shows pull requests, checks, issues or accounts. Putting one interface in between does three things:
- views stop depending on GitHub;
- each provider's quirks stay inside its own module;
- one set of contract tests proves every provider behaves the same through that interface.

## Goals

1. **One interface, `Forge`, in `src/forge/`** covering the shared ideas: change requests (PR / MR), reviews and
   comments, checks, issues, releases, accounts and the signed-in identity, permissions, and links in messages.
   Views only ever talk to `Forge`.
2. **Backends**: `forge/github` (today's `src/github/`, moved with no change in behaviour), then `forge/gitlab`
   (`glab`), then others as asked: Azure DevOps (`az repos`), Gitea/Forgejo (`tea`), Bitbucket (no official CLI, so D3).
3. **Capabilities**: each backend declares what it supports: draft change requests, required reviewers, auto-merge,
   merge trains, suggested changes, check re-runs, release assets. The UI hides or greys out what is missing, with
   the reason, and never asks which provider it is talking to.
4. **Neutral types**: `ChangeRequest`, `Review`, `ReviewComment`, `CheckRun`, `Issue`, `Release`, `ForgeAccount`,
   `Permission`. The glossary gets a row for each, with each provider's own word ("change request (GitHub: pull
   request; GitLab: merge request)"). The UI shows the provider's word.
5. **Picking the provider**: from each remote's URL host (github.com, gitlab.com, dev.azure.com, …). For a
   self-hosted server, a per-host override in settings says which backend it is. A repo with two remotes can use a
   different provider for each.
6. **Accounts that are not tied to GitHub**: D15's `GH_CONFIG_DIR` folder per account becomes a folder per account
   per provider (`GLAB_CONFIG_DIR`, …). The git credential helper is set per remote host. The token sign-in flow and
   its minimum-permission table become one per backend (a pure function per backend from features to permissions).
7. **The same rules as today**: each backend runs the provider's official CLI through `Runner`, as an argument
   vector, logged, with machine output parsed by a pure function with fixture tests. Background reads never prompt.
8. **Tests**: each backend has fixtures and a fake (`FakeForge`). Shared contract tests run the same scenarios
   against every backend's fake and parser.
9. **Links**: `#123`, `!45`, `AB#678` and the like are recognised by the backend, not by one GitHub-only rule.
10. **App updates stay on GitHub** (the app's own releases), whichever providers a repo uses.

## Phases

- **F0: the interface with GitHub behind it.** `src/forge/{mod,types,capabilities}.rs`, plus `forge/github` moved
  from `src/github/`. The views switch to `Forge`. No change a user can see; the whole existing test suite stays green.
  The glossary and `rulebook/git-integration.md` (and a new `rulebook/forges.md`) are updated.
- **F1: choosing the provider and per-host overrides.** Detect it from the remote URL. Add a Settings "Providers"
  section (host → backend) and a per-remote display in the repo's settings.
- **F2: accounts per provider.** Generalise `accounts.rs`: the top-bar switcher shows each account's provider, and
  the token flow and minimum-permission table become per backend. Repos that already have accounts keep them,
  migrated to the new folder layout.
- **F3: GitLab backend (`glab`).** Merge requests, approvals, pipelines (as checks), issues, releases. Uses the
  capabilities wherever it differs (merge trains yes, draft yes, auto-merge as "merge when pipeline succeeds").
- **F4: contract tests and `FakeForge`** across both backends; the docs for adding a backend (a skill:
  `rustygit-forges`).
- **F5: plain git and local git (no provider).** A `NoForge` backend for remotes with no provider: a bare SSH or
  HTTPS git server, a `file://` or folder path remote, or no remote at all. It declares no change-request, check or
  issue capabilities, so the UI shows only git features, cleanly and without errors. It covers creating and
  cloning a local bare repo as a remote, and treats a repo with no remote as fully supported. It ships with F0, so
  every view is proven to work with no provider.
- **F6: Azure DevOps (`az repos`, plus `az pipelines` for checks)**, with `AB#` work-item links.
- **F7: Gitea/Forgejo (`tea`).**
- **F8: Bitbucket**, as D3 decides.

## Progress

- **F0 done** (`fcdf02f`): `src/github` moved to `src/forge/github` unchanged; `Forge` trait, `ForgeKind`, `Target`,
  `Capabilities`, neutral type names (re-exports of GitHub's structs for now). Views, CLI pr/issue and the GitHub
  state call `Forge`. `rulebook/forges.md`, glossary rows.
- **F5 done** (`5082c0c`): `ForgeKind::Plain` / `NoForge`; `forge::detect` reads every URL form; plain git runs
  no provider command and hides the change request UI through capabilities.
- **F1 done** (`bb3c1e0`): `Settings::forge_hosts`, Settings > Advanced "Provider per host", Settings > Repository
  "Provider per remote"; the CLI honours overrides.
- **F2 done** (`5b87d66`): `<data>/forge-accounts/<backend>/<n>`, start-up migration of `gh-accounts/<n>` with saved
  choices rewritten; accounts carry their kind (shown in the switcher); per-backend permission table. The sign-in
  dialog itself is still GitHub's; the CLI does not migrate.
- **F4 done** (`35470ee`): `forge::fake::{FakeForge, contract}` across GitHub (FakeGh), NoForge and FakeForge;
  skill `git-eze-forges`.
- **F0/F2 gaps closed** (`a405ea9`): neutral types are own structs (`forge::types`), converted from GitHub with
  `From`; `Forge::releases` and `Forge::problem`, errors sorted per backend (`forge::problem(kind, e)`);
  capabilities `releases`, `token_signin`, `browser_signin`; the sign-in dialog asks `forge::signin` for the
  origin's provider (token page, CLI check, paste, login); the CLI migrates old account folders like the app
  (`forge::accounts::migrate_at_start`, not on a dry run).
- **F3 done** (`d05db2c`): `forge::gitlab::Gl` through `glab` (`--output json` and `glab api` only, checked in
  glab's docs 2026-12-16): merge requests, approvals, head-pipeline jobs as checks, pipelines as runs with re-run,
  issues, releases, default branch; self-hosted through `host=gitlab` overrides (`GITLAB_HOST`, `--hostname`,
  the server's own token page); `GLAB_CONFIG_DIR` accounts; token scope table; `FakeGlab` and the contract.
- **F3 gaps closed** (`20e3c22`): the command line's `pr` / `issue` open the repository's provider through
  `forge::Target` (`open_forge`, `open_with(dry_run)`), so GitLab works there (`no_provider` otherwise); the account
  switcher and "needs sign-in" list the repository's own provider and host (`AppState::forge_accounts`,
  `forge::accounts::for_host`, `chosen_dir`); Settings, Advanced, Programs has the glab path; the glab keyring
  guard (D5).
- **F6 done** (`682e36a`): `forge::azure::Az` through `az` (`--output json`, `--detect false`; commands checked in
  Microsoft's references 2026-12-16): pull requests, reviewers and votes, policy evaluations as checks, pipeline
  runs, open work items as issues (`az boards query`), `AB#` links (`app::links::Link::WorkItem`), user text in
  JSON files through `az devops invoke --in-file`, accounts per organisation (`AZURE_CONFIG_DIR`), PAT sign-in on
  stdin, the PAT scope table, the az path in Settings; `FakeAz` and the contract. Releases, re-runs and rebase
  merges are off or refused.
- **F7 done** (`389c572`): `forge::gitea::Tea` through `tea` (`--output json` tables only): pull requests (title only
  on create), merge, approve, checkout, issues, releases, accounts as tea configs (`XDG_CONFIG_HOME`), the token
  scope table, the tea path in Settings; `FakeTea` and the contract. Drafts, checks, runs, re-runs, comments,
  review text, descriptions and token sign-in are off or refused (tea takes text only as arguments, D6).
- **Left to do**: D3 (Bitbucket, not built); D4; check on a real machine that az's PAT storage separates
  `AZURE_CONFIG_DIR` folders (risk below); the exact key shapes of tea's JSON on a real tea (the fixtures follow
  its docs and a third-party parser).
- **Owed**: screenshots of the plain-git repo, the settings rows (provider per host and remote, the glab, az and
  tea paths), and a GitLab, Azure DevOps and Gitea repo's panel and sign-in dialog. The app starts with throwaway
  `GIT_EZE_*_DIR` folders and stays up, but screen capture fails in these sessions (CopyFromScreen "handle is
  invalid", again on 2026-12-16).

## Risks

- **The trait is shaped by GitHub alone.** GitLab (F3) is the test. Leave the trait free to change until F3 has
  landed, and only then call it stable.
- **CLIs differ in how complete their JSON output is.** `glab` and `az` don't offer `--json` on every command. A
  command with no machine output is not used (the "parse machine formats only" rule). The feature is marked
  unsupported in the capabilities instead.
- **glab keeps tokens in the system keyring keyed by host** (`glab:<host>:token`; keyring by default in new glab,
  glab MR 3528), shared by every `GLAB_CONFIG_DIR`. Handled by D5 (built: B, one account per host, until
  answered); a folder never signed in to the host is signed out without asking glab.
- **az's PAT may also be shared across `AZURE_CONFIG_DIR` folders** (it may sit in the system keyring per
  organisation, and `AZURE_DEVOPS_EXT_PAT` overrides every folder). Unverified: check on a real machine before
  calling Azure DevOps accounts per repo done.
- **tea's JSON keys** are snake-cased table headers with all-string values; a tea release that renames a column
  breaks a parser (the fixture tests show which).
- **Self-hosted servers** with old versions: detect the server's version where the CLI reports it, and turn off
  capabilities to match.

## Maintainer decisions

### D1. Should the provider interface (F0) be built before the CLI and AI plans?

status: answered

**Evidence:** The CLI plan's live control and the AI plan's PR-description and review features both call GitHub
code (`plans/cli-and-plugin.md`, `plans/ai-assist.md`). Every such call added before F0 has to be moved later.

- **A. F0 first (recommended).** Example: the CLI's `rustygit pr list` is written against `Forge` and works for
  GitLab the day F3 lands. Drawback: the CLI and AI work starts about one phase later.
- **B. CLI and AI first, F0 after.** Example: those features arrive sooner but only for GitHub, and F0 has to move
  their calls too. Drawback: more rework, and two shapes of the same code for a while.

**Recommendation:** A, because F0 changes no behaviour and makes every later feature work across providers.

**Answer:** B, CLI and AI first (maintainer, 2026-12-15). F0 follows them and moves their GitHub calls behind `Forge`.

### D2. Which provider comes second?

status: answered

**Evidence:** GitLab has an official CLI with JSON output (`glab`). Azure DevOps has `az repos` (an extension of
the large `az` CLI). Gitea/Forgejo have `tea`. Bitbucket has no official CLI.

- **A. GitLab (recommended).** Example: merge requests and pipelines from gitlab.com and self-hosted GitLab.
  Drawback: no help to Azure DevOps users until later.
- **B. Azure DevOps.** Example: work in company Azure repos with `AB#` work-item links. Drawback: `az` is a heavy
  install, and its PR model is further from GitHub's, so it tests the trait harder but takes longer.
- **C. Gitea/Forgejo.** Example: self-hosted lightweight servers. Drawback: a smaller audience.

**Recommendation:** A, because it is the closest second model and the most widely used after GitHub.

**Answer:** All of them: GitLab, Azure DevOps, Gitea/Forgejo and Bitbucket, plus plain git and local git (maintainer, 2026-12-15). See phases F3 to F7.

### D3. Where a provider has no official CLI (Bitbucket), may the app call its web API itself?

status: answered

**Evidence:** The non-negotiables allow the app's own network for author pictures only; everything else goes
through `git` or `gh` (`AGENTS.md`). Since 2026-12-15 the app may hand a credential straight to the user's
program, but never keeps one itself.

- **A. No: only providers with a CLI (recommended for now).** Example: Bitbucket shows plain git features
  (fetch, push, graph) but no pull requests. Drawback: Bitbucket users miss the PR features.
- **B. Yes, through a small HTTPS client with the token held only in the OS keyring.** Example: Bitbucket PRs work
  like GitHub's. Drawback: the app becomes something that stores a credential, which goes against the rule.

**Recommendation:** A, because it keeps "the app stores no login" true. Revisit it when someone asks for Bitbucket.

**Answer:** Reuse git's saved login (maintainer, 2026-12-16), after research (Sourcetree and GitHub Desktop keep a Bitbucket API token in the keychain through Git Credential Manager; app passwords stopped working 2026-06-09, atlassian.com/bitbucket/blog/app-passwords-bitbucket-cloud). Bitbucket PR calls ask the user's git for its saved login (`git credential fill`, matched by the repo's username so several accounts per host work), use it for that one HTTPS call and never store or log it.

### D4. GitLab has no "request changes" that glab can send: what should the button do on a GitLab repo?

status: answered

**Evidence:** glab offers `mr approve` and `mr revoke` but no request-changes command (glab docs, 2026-12-16);
`forge::gitlab::Gl::review` refuses it today with "leave a comment instead" (`src/forge/gitlab/mod.rs`).

- **A. Refuse with the reason (recommended, built).** Example: on merge request !42, "Request changes" shows
  "GitLab cannot request changes from here: leave a comment instead". Drawback: one more click to comment.
- **B. Withdraw my approval and post the text as a comment.** Example: the button runs `mr revoke 42` and adds the
  note. Drawback: it reads like a block to the author but blocks nothing on GitLab.
- **C. Hide the button on GitLab** through a new capability. Example: only Approve and Comment show. Drawback: one
  more capability for one button.

**Recommendation:** A, because it never pretends GitLab did something it did not.

**Answer:** C, hide the button on GitLab through a capability (maintainer, 2026-12-16).

### D5. glab shares one keyring token per host across account folders: where should the app's GitLab sign-in keep the token?

status: answered

**Evidence:** glab stores tokens in the OS keyring as `glab:<host>:token` (glab MR 3528, "store credentials in OS
keyring by default"; `glab auth login` docs, checked 2026-12-16); the entry does not depend on `GLAB_CONFIG_DIR`, so
two app folders for gitlab.com would both read whichever token was saved last.

- **A. In the account folder's own file (recommended).** Example: signing in a second gitlab.com account
  runs `glab auth login --stdin --insecure-storage` with `GLAB_CONFIG_DIR=<data>/forge-accounts/gitlab/2`, the token
  lands in that folder's `config.yml`, and a folder with no token there is shown signed out. Drawback: the token
  is a file in the app's data folder (readable by the user's account) rather than in the keyring.
- **B. Keep the keyring and allow one account per GitLab host (built: B as the safe default until answered).** Example: "Add another GitLab account" is greyed
  for gitlab.com once one is signed in. Drawback: no work and personal accounts side by side on one host.
- **C. Keep the keyring and warn.** Example: the switcher shows two accounts but both act as the last one signed
  in, with a notice. Drawback: actions run as the wrong person.

**Recommendation:** A, because each account must act as itself, and the folder is the user's own data.

**Built: B as the safe default until answered** (2026-12-16, `phase/25a-safety`): A writes a plain-text token in
the app's data folder, which bends "the app never stores a credential". The switcher's "Add account" is greyed
with the reason once a GitLab host has an account. A's code was removed (it is in phase 24a's history); building A
again is the sign-in flag, the file check and the switch. No other backend writes a token file: gh and az keep
their own stores, tea takes no token from the app.

**Answer:** B, keyring with one account per GitLab host (maintainer, 2026-12-16), after research: glab has no supported multi-account-per-host (gitlab-org/cli#1134; docs.gitlab.com/cli/configuration). Revisit if glab adds it.

### D6. tea takes descriptions, comments and tokens only as command arguments: what should Gitea repos do?

status: answered

**Evidence:** `tea pulls create --description`, `tea comment <text>`, `tea pulls reject <reason>` and `tea login add
--token` all take the text as an argument (tea's CLI docs, 2026-12-16); the app's rule is that user text and
tokens never go on a command line (`AGENTS.md`, "Commands are argument vectors"). tea has no raw API command with a
file body that was found.

- **A. Refuse those with the reason (recommended, built).** Example: opening a pull request with a description on
  codeberg.org says "a description: tea cannot do this from here, use the website"; with no description it opens.
  Sign-in is `tea login add` in a terminal. Drawback: comments and request-changes need the website.
- **B. Allow the argument for Gitea only.** Example: the description is passed as `--description "..."`.
  Drawback: the text shows in process lists and the command log, against a non-negotiable.
- **C. Call Gitea's REST API directly for those.** Example: comments posted over HTTPS with tea's saved token.
  Drawback: the app reads a token, which "No login, no tokens" forbids (and D3 is still open for Bitbucket).

**Recommendation:** A, because it keeps both non-negotiables and says plainly what to do instead.

**Answer:** B, pass the text as an argument for Gitea (maintainer, 2026-12-16), after a plain-words explanation that it is visible to other programs and in the command log. Needs the rule's exception written in `AGENTS.md` and the rulebook (Gitea/tea only).
