---
area: network-and-privacy
---

# Accounts and sign-in

How a user signs in to GitHub through Git-eze. Rules: `rulebook/network-and-privacy.md`.

## Decisions

### D1. May the user paste a GitHub token into Git-eze itself, rather than only into gh's prompt in a terminal?

status: applied

**Answer:** Yes (maintainer's decision, 2026-12-15): "the same as the user pasting it". Git-eze may take a
credential in, but never stores, logs or sends it anywhere except straight to the user's git or gh, which keep it.
Landed in `github::token_login::paste_login` (stdin to `gh auth login --with-token`, wiped after; only the argv is
logged), first behind the Accounts page's "Sign in with a token" guide and since phase 18b the "Sign in to GitHub"
dialog's "Paste a token"; the rule is in `AGENTS.md` and
`rulebook/network-and-privacy.md`.

### D2. Should Git-eze offer its own browser sign-in (OAuth) beside gh, glab, az and git?

status: applied

**Evidence:** A browser sign-in without the provider's command-line program needs an OAuth app registered with
each provider, whose client ID ships inside Git-eze, and the app holding tokens itself.

**Answer:** No (maintainer, 2026-12-16). Sign-in stays with the user's own programs, plus the token paste of D1.
Not to be re-proposed without a new reason.

### D3. May Git-eze take a name and password for git over HTTPS, not only a token?

status: applied

**Answer:** Yes (maintainer, 2026-12-22): "We should allow for HTTPS passwords also, however by default we want to
offer PAT tokens. We can offer direct calls out. For gh, we should ideally use that as it uses our PAT token flow, but
we should be open to how people work." The token stays the first choice. The user's git keeps what is typed
(`git credential approve`), never the app. Landed in `git::saved_login` and the sign-in dialog; the rule is in
`rulebook/network-and-privacy.md`, "Signing in to git with a name and a token or password".
