# Network and privacy

Written by agents and can be wrong: the maintainer is the authority.

- **No login, no tokens.** Git work runs the user's `git`; GitHub work runs the user's `gh`. Nothing reads or
  stores a credential; credentials stay in git's helpers and `gh`'s store. Reason: the maintainer's founding
  direction (2026-12-14), and no credential code means no credential bugs.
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
  missing or signed out the panel says so with the next step (`gh auth login` in a terminal); the app never
  signs in itself. Links (a pull request, a check's logs) open in the OS browser (`cx.open_url`): the app makes
  no request of its own. Reads back off when GitHub's rate limit is reached and run on a timer only while the
  window is focused. Code: `src/github/`, `ui::workspace::github`.
- **Accounts per repository** (maintainer's request, 2026-12-15; D15): an extra GitHub account lives in a gh config
  folder of its own under the app's data folder (`gh-accounts/<n>`), passed to gh as `GH_CONFIG_DIR` through
  `Runner` for the repositories that chose it (`RepoPrefs::gh_account`). The user signs it in themselves with `gh
  auth login --web` in a terminal the app opens; gh stores the token in the system credential store. The app reads
  logins only, never runs `gh auth switch` (it would change the account of every terminal) and never passes
  `GH_TOKEN` (it would mean reading a token). Git sign-in per repository is only a hint to the user's credential
  helper, `credential.<scheme://host>.username` and `credential.useHttpPath` written with `git config --local`;
  the commit identity likewise (`user.name`, `user.email`, local). No password is read or stored, and nothing
  outside that repository's local config changes. With one account and one login nothing shows. Code:
  `src/github/accounts.rs`, `src/git/credentials.rs`, `ui::workspace::accounts`.
- **`no_avatars = true` in settings turns all of it off**; initials on a name-picked colour are shown instead.
- **Updates go through `gh`** (maintainer's request, 2026-12-15): RustyGit's own releases (the repo is private,
  so `gh release` with the user's sign-in) and `josh`'s published binaries are downloaded by `gh release
  download`, checked against their published SHA-256, and installed only after the user confirms. `git` and `gh`
  update through their own channel on that system (`git update-git-for-windows`, the OS package manager), shown
  as the exact command first. Checks run at most once a day and are off with `no_update_check = true`.
  Archives are unpacked by the system `tar` through `Runner`. Code: `src/updates/`, `ui::workspace::updates`.
- **Anything else that needs the network goes through `git` or `gh`.** A new network call of the app's own is the
  maintainer's decision, asked first.
- **Tests make no network calls**: avatar tests cover the pure URL and hash functions only; GitHub tests parse
  recorded fixtures, check argument vectors and run flows through a fake `gh` script (`github::fake::FakeGh`).
  Nothing is created, commented, merged or closed on GitHub by a test or an agent's check.
- Never log a credential, a token or the user's file contents.
