---
area: network-and-privacy
---

# Accounts and sign-in

How a user signs in to GitHub through RustyGit. Rules: `rulebook/network-and-privacy.md`.

## Decisions

### D1. May the user paste a GitHub token into RustyGit itself, rather than only into gh's prompt in a terminal?

status: applied

**Answer:** Yes (maintainer's decision, 2026-12-15): "the same as the user pasting it". RustyGit may take a
credential in, but never stores, logs or sends it anywhere except straight to the user's git or gh, which keep it.
Landed in `github::token_login::paste_login` (stdin to `gh auth login --with-token`, wiped after; only the argv is
logged), first behind the Accounts page's "Sign in with a token" guide and since phase 18b the "Sign in to GitHub"
dialog's "Paste a token"; the rule is in `AGENTS.md` and
`rulebook/network-and-privacy.md`.
