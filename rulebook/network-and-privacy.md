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
- **`no_avatars = true` in settings turns all of it off**; initials on a name-picked colour are shown instead.
- **Anything else that needs the network goes through `git` or `gh`.** A new network call of the app's own is the
  maintainer's decision, asked first.
- **Tests make no network calls**: avatar tests cover the pure URL and hash functions only.
- Never log a credential, a token or the user's file contents.
