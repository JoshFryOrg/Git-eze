# Network and privacy

Written by agents and can be wrong: the maintainer is the authority.

- **No credential is kept.** Git work runs the user's `git`; GitHub work runs the user's `gh`. The app never
  stores, logs or sends a credential anywhere except handing it straight to the user's git or gh, which keep it
  in git's helpers and gh's store (maintainer's decision, 2026-12-15, replacing "nothing reads a credential" of
  2026-12-14; `decisions/accounts.md` D1). Reason: pasting into the app is the same as the user pasting it into
  gh; keeping nothing means no stored secret to leak.
- **Sign in to GitHub** (phase 18b replaced phase 15b's Accounts card with a dialog, `ui::tab::signin_dialog`,
  pure parts `github::signin_flow`, `github::token_login`): "Paste a token" (default) or "Sign in with the browser".
  The browser way runs `gh auth login --web` with the account's `GH_CONFIG_DIR` and no terminal: gh, run without
  one, prints the one-time code and the device page and waits (`token_login::browser_login`,
  `signin_flow::device_prompt`); the app shows the code and opens the page; Cancel kills gh. A fine-grained token pasted into a masked field goes to `gh auth login --hostname github.com --git-protocol
  https --with-token` on stdin with the account's `GH_CONFIG_DIR`; the field is emptied (which drops its undo
  history) at once and the string overwritten after gh reads it; `Runner` logs the argv only, never stdin (a
  test checks the log entry). After either way, without being asked, git
  in that repository only gets `credential.https://github.com.helper` set with `git config --local`: an empty
  entry (so a global helper is not asked first), then a guarded `!D='<folder>'; grep -qs '^github[.]com:' "$D/hosts.yml" && GH_CONFIG_DIR="$D" '<gh>' auth git-credential`
  (git runs `!` helpers through `sh`, Git for Windows too, so both are single-quoted with forward slashes;
  tested with a real `git credential fill`). The check reads `gh auth status --hostname github.com --json
  hosts`: host, login and `tokenSource` (`keyring`, a `hosts.yml` path meaning plain text, or a `*TOKEN`
  variable); the worst finding shows as one line with one Fix (`signin_flow::problem`: plain text or no sign-in,
  "Sign in again"; another account, "Use @x here"). The account is saved as the repository's choice. Suggested
  permissions are worked out from the repository (`signin_flow::suggested_features`: a GitHub remote means
  Contents and Pull requests, read and write), shown as one line, with the checklist behind "Change…". The
  table is `github::permissions::needs` (Metadata always; Checks is not available to
  fine-grained tokens, so Actions and Commit statuses read stand in). A write refused for want of a permission
  (git's 403, gh's "Resource not accessible by personal access token") is shown in plain words by
  `ui::tab::signin_dialog::refusal_text`; read features are never hidden.
- **An account folder with no sign-in gives git nothing** (fixed 2026-12-15). gh's `ActiveToken` falls back to
  the unkeyed `gh:github.com` entry in the system credential store (`TokenFromKeyring(host)`, empty user,
  gh 2.103.3 `internal/config/config.go`), which holds whichever account last signed in anywhere, so a fresh
  `GH_CONFIG_DIR` used to answer with the user's default account. The repo-local helper therefore asks gh only
  when the folder's `hosts.yml` has a `github.com:` entry (`token_login::helper_value`, tested with a real
  `git credential fill`). `gh auth status` in such a folder can still show that fallback, so the check stays.
- **The app's only network of its own is author pictures** (maintainer's request, 2026-12-14): public images over
  HTTPS with no credentials, from GitHub (`avatars.githubusercontent.com`, `github.com/<login>.png`) or Gravatar
  (sent a SHA-256 of the normalised email, `d=404`), cached on disk in the OS cache dir, misses remembered 7 days.
  The commit-author lookup goes through `gh api`, not our own HTTP. Code: `src/avatar/`.
- **Remote pictures** (maintainer's request, 2026-12-14): a GitHub remote (https, ssh or scp-style URL) is shown
  with its owner's public picture, `https://github.com/<owner>.png?size=64`, through the same module, cache and
  `no_avatars` switch (`avatar::resolve_owner`). One per remote, cached; other hosts, no network or a failed fetch
  get a circle with the remote's initial.
- **Pictures in pull request and issue text** (maintainer, 2026-12-21, `decisions/pr-and-issue-views.md` D1):
  fetched through the provider's own program so private attachments show, never the app's own network.
  GitHub: `gh api --method GET <address>` for GitHub's attachment and image hosts only (`github.com/user-attachments/`
  and `/assets/`, `user-images`, `private-user-images`, `raw` and `avatars.githubusercontent.com`); gh signs in
  for its own hosts and follows the redirect to the stored file. GitLab: `glab api projects/<id>/uploads/<secret>/<file>`
  for the project's own uploads on its host. Argument vectors through `Runner`, `Mode::Background`, asked when the
  text is drawn, once per address per session. A picture on any other host, or over `http://`, stays its alt
  text as a link and is never fetched. Each answer is capped at 10 MB and kept only if its first bytes are PNG,
  JPEG, GIF or WebP (no SVG); it is cached under the cache folder (`GIT_EZE_CACHE_DIR`)`/pictures`, keyed by a
  SHA-256 of provider, repository and address, the folder trimmed to 200 MB oldest first. Until it arrives, and on
  any failure, the alt-text link shows (a click opens the browser); a shown picture is linked to its address.
  Off with `no_body_pictures = true` (Settings, Appearance). The file preview never fetches pictures.
  Code: `forge::pictures`, `Forge::owns_picture` / `Forge::picture`, `ui::tab::github::pictures`.
- **GitHub work runs only through `gh`** (phase 10): every call through `Runner` (logged), `-R owner/repo`,
  `--json` output, `GH_PROMPT_DISABLED=1` so gh never prompts; reads `Mode::Background`, actions `Mode::User`.
  Sign-in state comes from `gh auth status --json hosts` (the login only; never `--show-token`). When gh is
  missing or signed out the panel says so with a "Sign in to GitHub" button that opens the dialog. Starting
  a pull request with no account opens it and carries on once signed in. A push runs through git first;
  after a successful push, a GitHub repository with no chosen or available gh account gets a one-time
  "Sign in to GitHub for this repo?" offer with Sign in / Not now. The offer is remembered per repository
  (`RepoPrefs::push_signin_offered`), and never blocks or repeats the completed push (maintainer, 2026-12-16).
  Links (a pull request, a check's logs) open in the OS browser (`cx.open_url`): the app makes
  no request of its own. Reads back off when GitHub's rate limit is reached and run on a timer only while the
  window is focused. Code: `src/forge/`, `ui::tab::github`.
- **Accounts per repository** (maintainer's request, 2026-12-15; D15): an extra GitHub account lives in a gh config
  folder of its own under the app's data folder (`forge-accounts/github/<n>`; `gh-accounts/<n>` before forges F2, moved at the app's start), passed to gh as `GH_CONFIG_DIR` through
  `Runner` for the repositories that chose it (`RepoPrefs::gh_account`). The user signs it in with
  the "Sign in to GitHub" dialog above ("Add account…" in the switcher, Add account in Settings); gh stores the token in the system credential store. The app reads
  logins only, never passes `GH_TOKEN` (it would mean reading a token), and runs `gh auth switch` only under the
  terminal-follow setting below. Git sign-in per repository is only a hint to the user's credential
  helper, `credential.<scheme://host>.username` and `credential.useHttpPath` written with `git config --local`;
  the commit identity likewise (`user.name`, `user.email`, local). No password is read or stored, and nothing
  outside that repository's local config changes. With one account and one login nothing shows. Code:
  `src/forge/accounts.rs`, `src/git/credentials.rs`, `ui::tab::accounts`.
- **The account switcher and terminal follow** (maintainer's request, 2026-12-15, phase 13e): the top bar shows
  the tab's account and switches it for that repository; nothing outside the app changes. Only when the user
  turns on "Terminals follow the app's GitHub account" (`terminals_follow_account`, **off by default**: the
  maintainer's answer, "Setting, off by default") does opening a repository or switching tabs run `gh auth switch
  --hostname github.com --user <login>` in the user's own gh config, through `Runner`, and only when that login
  is already signed in there (read from `gh auth status --json hosts`); otherwise the app says so and names `gh
  auth login`, and never signs in or copies an account between folders. Reason: `gh auth switch` changes the
  account of every terminal on the machine, so it happens only when the user asked for exactly that. Author
  pictures' `gh api` lookups use the repository's account. Code: `github::accounts::follow_terminals`.
- **The built-in terminal gets the repository's account as a folder, never a token** (D15; 2026-12-22): a
  repository with an account of its own starts the shell with that provider's config folder set (`GH_CONFIG_DIR`,
  `GLAB_CONFIG_DIR`, `AZURE_CONFIG_DIR`), so `gh` typed there acts as the account the app shows; with no account
  chosen nothing is set. It is set when the shell starts, so a later choice needs "Start again". Gitea's is
  left alone: its folder is `XDG_CONFIG_HOME`, which would move every other program's settings too. What is typed
  and shown is never logged, kept or sent (`rulebook/git-integration.md`, "The terminal"). Code:
  `ui::tab::terminal::account_env`.
- **`no_avatars = true` in settings turns all of it off**; initials on a name-picked colour are shown instead.
- **Updates go through `gh`** (maintainer's request, 2026-12-15): Git-eze's own releases (the public repo,
  read by `gh release` with the user's sign-in; `Rix-Group/Git-eze`; asset names start `git-eze-`) and `josh`'s published binaries are downloaded by `gh release
  download`, checked against their published SHA-256, and installed only after the user confirms. On Windows
  Git-eze's update is its `.msi`, started as `msiexec /i <file> GITEZE_UPDATE=1` through `Runner` while the app
  quits, with the installer's own screens (D14, D17, 2026-12-22); elsewhere the `tar.gz` is unpacked and swapped in. `git` and `gh`
  update through their own channel on that system (`git update-git-for-windows`, the OS package manager), shown
  as the exact command first. Checks run at most once a day and are off with the "Check for updates daily" switch in Settings > Advanced (`no_update_check`).
  Archives are unpacked by the system `tar` through `Runner`. Code: `src/updates/`, `ui::tab::updates`.
- **"What's new"** (maintainer, 2026-12-29) reads the release descriptions a program's maker wrote on GitHub, when the user
  opens it and never before: through `gh`, or directly for Git-eze's own without it. They are drawn as Markdown with no
  picture fetched (`updates::notes`, `ui::markdown::view`).
- **Without a working `gh`, the app's own updates come straight from GitHub** (maintainer, 2026-12-22: "We can offer
  direct calls out. For gh, we should ideally use that as it uses our PAT token flow, but we should be open to how
  people work."). `updates::direct::source` picks gh whenever it is there and signed in. The direct way asks only
  `api.github.com` and `github.com`, and follows a redirect itself, only over HTTPS and only to the two hosts GitHub
  serves release files from (`FILE_HOSTS`). No credential, cookie or detail of the user goes with it; the version
  choice, SHA-256 check and confirmation are the same; sizes are capped; being offline or over GitHub's hourly limit
  is said plainly. "Check for updates daily" turns it off too. josh, git and gh still need gh to look for a newer one.
- **Anything else that needs the network goes through `git` or `gh`.** A new network call of the app's own is the
  maintainer's decision, asked first.
- **Tests make no network calls**: avatar tests cover the pure URL and hash functions only; GitHub tests parse
  recorded fixtures, check argument vectors and run flows through a fake `gh` script (`github::fake::FakeGh`).
  Nothing is created, commented, merged or closed on GitHub by a test or an agent's check.
- Never log a credential, a token or the user's file contents, or a prompt or AI answer.
- **AI assistance through provider programs** (maintainer's request, 2026-12-15; `decisions/ai-assist.md`, D1-D7). Code:
  `src/ai/`.
  - The provider is the user's own program (`claude` first), found in settings then on `PATH` (`ai::locate`), run
    through `Runner` as an argument vector. The one other way is a hosted service the user set up with their own key
    (below).
  - **No tools, no session, no customisations**: every call is `claude -p --output-format stream-json --verbose
    --include-partial-messages --json-schema <schema> --tools "" --permission-mode dontAsk
    --no-session-persistence --strict-mcp-config --disable-slash-commands --system-prompt <one fixed line>`, plus
    `--safe-mode` (no CLAUDE.md, skills, plugins, hooks or MCP servers) unless the profile opted in to the
    repository folder (D4), whose warning says the repository's own Claude hooks and tools may run then. The
    default working folder is the app's empty `<data>/ai/work`. Reason: `claude -p` runs a folder's hooks and
    `.mcp.json` servers even untrusted (code.claude.com/docs/en/headless), and a cloned repository must never run
    code because the user asked for a commit message. Flags were checked against `claude --help` 2.1.346 and the
    headless docs on 2026-12-16 (`ai::claude::args`).
  - **Input goes on stdin** (the task's instructions and the data), never argv, under the app's cap (200 KB,
    `ai::context::Limits`; the CLI's own cap is 10 MB). The command log records the argv and `[stdin: N bytes]`,
    never the stdin, the streamed text or the answer.
  - **Only on a user action**, with a timeout (`Profile::timeout_secs`, 120 by default) and Cancel; never in the
    background.
  - **The privacy filter** (`ai::context`, `ai::secrets`): only tracked or staged content goes; skipped and listed
    in the preview are ignored paths, binary files, LFS pointers, files over 256 KB of diff, lockfiles over 50 KB
    (as "lockfile changed: N lines"), secret-looking paths (`.env*`, `*.pem`, `*.key`, `id_rsa*`, `*.p12`,
    `*.pfx`, `credentials*`, `*.kdbx`) and any file with a secret-looking line (a private key block, `AKIA...`,
    `ghp_`/`github_pat_`, `sk-`, `xoxb-`/`xoxp-`). Past the total cap the largest files are cut to their stat line.
  - **The preview** ("What will be sent"): files with sizes, skipped files with reasons, and the full text behind
    "Show full text". A one-time notice says what is sent the first time anything would be (D1,
    `AiSettings::notice_seen`); the preview shows again whenever something was skipped as a secret.
  - **Accounts**: another Claude account is a config folder of its own, `<data>/ai-accounts/claude/<n>`, passed as
    `CLAUDE_CONFIG_DIR`; the user signs it in with `claude auth login` in a terminal the app opens (D5). An
    existing CLI-signed folder is an advanced option. The app reads `claude auth status` (account and billing
    kind) only; it never sets `ANTHROPIC_API_KEY` or `CLAUDE_CODE_OAUTH_TOKEN` and never reads a credential.
    `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1` is set for the app's calls.
  - **Cost** is shown, and the per-call cap `--max-budget-usd` passed, only when `claude auth status` reports an
    API key or console billing (D6).
  - **The app writes, never the provider**: a suggestion is applied by the app's typed writes after the user
    accepts it.
  - **Tests make no AI calls**: a fake provider program (`ai::fake::FakeClaude`), recorded JSON fixtures, and a local
    test server for the hosted service.
- **Codex** (maintainer, 2026-12-29; `decisions/ai-assist.md` D12; `src/ai/codex/`) is held to the same rules as `claude`:
  input on stdin, the same filter, preview, limits and Cancel, on a user action only.
  - **Its tools are kept off by more than one lock**, because it is an agent with a shell: `args::FEATURES_OFF` turns off
    each thing it can do (`code_mode_host`, `shell_tool` and the rest), the sandbox is read-only with approvals never
    given, it runs in the app's empty folder with no settings, rules, servers or repository instructions read, and **the
    run is stopped the moment it reports a tool of any kind**. Reason: a tool that read a file would send it past the
    privacy filter, and the diff it is given is someone else's text.
  - **It fails closed**: Codex refuses to start on a switch it does not know, before it asks anything, and the app says
    this version cannot be used. Never answer that by dropping the switch.
  - **Checked by reading its request**, not only its docs (codex-cli 0.180.0, 2026-12-29): `codex` pointed at a stand-in
    model server on the same computer, which then tried to read a file through every tool left. `git-eze-ai` says how;
    do it again before changing a switch or when Codex changes its tools.
  - What still goes with a request: the user's own `AGENTS.md` from their Codex folder, which has no switch. The one-time
    notice says so.
  - `codex login status` is read by its exit code only: its words can hold part of an API key, so they are
    dropped before the command log (`Runner::run_unquoted_async`). A call's own stderr is kept out of it too
    (`Runner::private_errors`): OpenAI names part of a key it refuses. Codex reports no cost and
    takes no cap, so neither is shown (D6).
- **AI through a hosted service** (maintainer, 2026-12-22: "We can offer direct calls out."; `decisions/ai-assist.md`
  D11). Code: `src/ai/hosted/`. One service so far, the Anthropic Messages API.
  - **Off until the user sets it up** in Settings (or `git-eze-cli ai key-set`) with a key of their own, and then on a
    user action only, through the same filter, limits, timeout and Cancel as the program. Its one-time notice is its
    own (`AiSettings::services_seen`): it names the service and says each request is charged to the user's account.
  - **The key** is typed into a masked field, or read from stdin, held as a `secret::Secret`, and tried with a free
    request before it is kept. It lives in the system's credential store (`hosted::key`), is never shown again, and
    Remove deletes it. With no store, the app says so and holds it in memory until it closes; the command line, which
    would forget it at once, refuses. A run with `GIT_EZE_DATA_DIR` never touches the store.
  - **It goes into one header, to `api.anthropic.com`, over HTTPS.** No redirect is followed. An error holds the
    kind, status and request id, never the service's own text, which could quote what was sent. The command log
    says `POST <address> [N bytes]`. `logging::allowed` drops `ureq`'s trace events, which would print headers.
  - **Cost**: every request is charged, so the price is always shown, and the longest answer asked for is worked out
    from the profile's cap (`max_cost_usd`). A second model standing in for one that declined can go past the cap.
- **The control channel is local only** (CLI plan D3, phase 4; `src/control/`): a per-user named pipe on Windows
  (DACL granting only the current user's SID, `PIPE_REJECT_REMOTE_CLIENTS`, the first instance claimed so the name
  cannot be squatted) or a Unix socket (0700 folder, 0600 socket, the peer's uid checked), never a TCP port.
  Requests carry a per-start token from `control.json` in the data folder (0600), compared without an early exit.
  The name hashes the user and the data folder, so a throwaway run never answers for the real app. Requests are a
  closed enum: what the app's menus do with windows and tabs, and reading the command log; nothing destructive,
  no command to run. Reason: any process of the same user can already run git and edit the settings, so the
  channel adds no power such a process lacks, and other users and the network cannot reach it at all.

## Bitbucket Cloud exception (maintainer, 2026-12-16)

Bitbucket Cloud is the authorized exception to the provider CLI and direct-network rules above.
`forge::bitbucket` asks the user's git for a saved credential using `git credential fill` through
`Runner::credential` (`Credential::Fill`), in background mode with prompts disabled (`GCM_INTERACTIVE=Never` too).
Git applies the repository's configured credential username and helper, with its default selection when
no username is configured. The app consumes the password as an API Bearer token for one HTTPS request to
`api.bitbucket.org/2.0/`, then drops the credential. The Bitbucket code never stores, logs, approves or rejects credentials;
git remains their owner. No credential cache, token environment variable or app account folder is used.

The transport refuses redirects and non-API pagination links, bounds each response and request duration,
and returns fixed errors instead of HTTP response text. Credential-helper stderr is discarded before logging
or constructing an error; helper stdout is never logged and its buffer is cleared after the exchange.
Tests use an injected transport and throwaway git repositories, never the real provider or saved credentials.

Sources checked 2026-12-16: https://support.atlassian.com/bitbucket-cloud/docs/using-api-tokens/
(API tokens support Bearer authentication without the REST Basic-auth email),
https://developer.atlassian.com/cloud/bitbucket/rest/api-group-pullrequests/ (PR API).

## Signing in to git with a name and a token or password (2026-12-22)

The maintainer, 2026-12-22: "We should allow for HTTPS passwords also, however by default we want to offer PAT
tokens. We can offer direct calls out. For gh, we should ideally use that as it uses our PAT token flow, but we
should be open to how people work." So (`git::saved_login`, `ui::tab::signin_git`, `git-eze-cli account git-save`):

- **A token stays first and is the default**; "Use a name and password" is the second choice, for any HTTPS remote.
  GitHub tokens still go to gh where it is installed. Plain HTTP is refused: it sends the password in the open.
- **The user's git keeps it, never the app**: `git credential approve` on stdin. It is read back once with `fill`,
  because `approve` says nothing when a helper drops what it is given, then tried with `ls-remote`. One the server
  refuses is forgotten at once (`git credential reject`), so it can be typed again.
- **No helper set up is said before anything is typed**, and there is then no field. `store` (a plain text file) and
  `cache` (memory) are named as what they are.
- **Hosts known to refuse account passwords** (`Target::tokens_only`: GitHub, Bitbucket Cloud, Azure DevOps; checked
  against their docs 2026-12-22) lead back to a token. GitLab and Codeberg refuse one only with two-step sign-in, so
  the screen says to use a token then.
- **The text lives in a `secret::Secret`** (its `Debug` hides it, wiped on drop). It is in no argument, address, log,
  error or setting, and everything a helper prints is dropped (`runner::Credential`). The tests use a made-up secret
  and look for it in each.
