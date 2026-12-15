# Network and privacy

Written by agents and can be wrong: the maintainer is the authority.

- **No credential is kept.** Git work runs the user's `git`; GitHub work runs the user's `gh`. The app never
  stores, logs or sends a credential anywhere except handing it straight to the user's git or gh, which keep it
  in git's helpers and gh's store (maintainer's decision, 2026-12-15, replacing "nothing reads a credential" of
  2026-12-14; `decisions/accounts.md` D1). Reason: pasting into the app is the same as the user pasting it into
  gh; keeping nothing means no stored secret to leak.
- **Sign in with a token** (phase 15b, Settings > Accounts, `github::token_login`, `ui::workspace::token_login`):
  a fine-grained token pasted into a masked field goes to `gh auth login --hostname github.com --git-protocol
  https --with-token` on stdin with the account's `GH_CONFIG_DIR`; the field is emptied (which drops its undo
  history) at once and the string overwritten after gh reads it; `Runner` logs the argv only, never stdin (a
  test checks the log entry). gh's own prompt in a terminal and its browser flow stay as alternatives. Then git
  in that repository only gets `credential.https://github.com.helper` set with `git config --local`: an empty
  entry (so a global helper is not asked first), then a guarded `!D='<folder>'; grep -qs '^github[.]com:' "$D/hosts.yml" && GH_CONFIG_DIR="$D" '<gh>' auth git-credential`
  (git runs `!` helpers through `sh`, Git for Windows too, so both are single-quoted with forward slashes;
  tested with a real `git credential fill`). The check reads `gh auth status --hostname github.com --json
  hosts`: host, login and `tokenSource` (`keyring`, a `hosts.yml` path meaning plain text, or a `*TOKEN`
  variable), with a warning for plain text (sign in again), errors and an unexpected account. Suggested
  permissions come from one table, `github::permissions::needs` (Metadata always; Checks is not available to
  fine-grained tokens, so Actions and Commit statuses read stand in). A write refused for want of a permission
  (git's 403, gh's "Resource not accessible by personal access token") is shown in plain words by
  `ui::workspace::token_login::refusal_text`; read features are never hidden.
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
- **GitHub work runs only through `gh`** (phase 10): every call through `Runner` (logged), `-R owner/repo`,
  `--json` output, `GH_PROMPT_DISABLED=1` so gh never prompts; reads `Mode::Background`, actions `Mode::User`.
  Sign-in state comes from `gh auth status --json hosts` (the login only; never `--show-token`). When gh is
  missing or signed out the panel says so with the next step (`gh auth login` in a terminal, or the token
  sign-in below, which hands a pasted token to gh). Links (a pull request, a check's logs) open in the OS browser (`cx.open_url`): the app makes
  no request of its own. Reads back off when GitHub's rate limit is reached and run on a timer only while the
  window is focused. Code: `src/github/`, `ui::workspace::github`.
- **Accounts per repository** (maintainer's request, 2026-12-15; D15): an extra GitHub account lives in a gh config
  folder of its own under the app's data folder (`gh-accounts/<n>`), passed to gh as `GH_CONFIG_DIR` through
  `Runner` for the repositories that chose it (`RepoPrefs::gh_account`). The user signs it in with `gh
  auth login --web` in a terminal the app opens, or with the token sign-in below; gh stores the token in the system credential store. The app reads
  logins only, never passes `GH_TOKEN` (it would mean reading a token), and runs `gh auth switch` only under the
  terminal-follow setting below. Git sign-in per repository is only a hint to the user's credential
  helper, `credential.<scheme://host>.username` and `credential.useHttpPath` written with `git config --local`;
  the commit identity likewise (`user.name`, `user.email`, local). No password is read or stored, and nothing
  outside that repository's local config changes. With one account and one login nothing shows. Code:
  `src/github/accounts.rs`, `src/git/credentials.rs`, `ui::workspace::accounts`.
- **The account switcher and terminal follow** (maintainer's request, 2026-12-15, phase 13e): the top bar shows
  the tab's account and switches it for that repository; nothing outside the app changes. Only when the user
  turns on "Terminals follow the app's GitHub account" (`terminals_follow_account`, **off by default**: the
  maintainer's answer, "Setting, off by default") does opening a repository or switching tabs run `gh auth switch
  --hostname github.com --user <login>` in the user's own gh config, through `Runner`, and only when that login
  is already signed in there (read from `gh auth status --json hosts`); otherwise the app says so and names `gh
  auth login`, and never signs in or copies an account between folders. Reason: `gh auth switch` changes the
  account of every terminal on the machine, so it happens only when the user asked for exactly that. Author
  pictures' `gh api` lookups use the repository's account. Code: `github::accounts::follow_terminals`.
- **`no_avatars = true` in settings turns all of it off**; initials on a name-picked colour are shown instead.
- **Updates go through `gh`** (maintainer's request, 2026-12-15): RustyGit's own releases (the repo is private,
  so `gh release` with the user's sign-in) and `josh`'s published binaries are downloaded by `gh release
  download`, checked against their published SHA-256, and installed only after the user confirms. On Windows
  RustyGit's update is its `.msi`, started as `msiexec /i <file> /passive` through `Runner` while the app quits
  (D14, 2026-12-15); elsewhere the `tar.gz` is unpacked and swapped in. `git` and `gh`
  update through their own channel on that system (`git update-git-for-windows`, the OS package manager), shown
  as the exact command first. Checks run at most once a day and are off with `no_update_check = true`.
  Archives are unpacked by the system `tar` through `Runner`. Code: `src/updates/`, `ui::workspace::updates`.
- **Anything else that needs the network goes through `git` or `gh`.** A new network call of the app's own is the
  maintainer's decision, asked first.
- **Tests make no network calls**: avatar tests cover the pure URL and hash functions only; GitHub tests parse
  recorded fixtures, check argument vectors and run flows through a fake `gh` script (`github::fake::FakeGh`).
  Nothing is created, commented, merged or closed on GitHub by a test or an agent's check.
- Never log a credential, a token or the user's file contents.
