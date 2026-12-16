# Providers (forges)

Written by agents and can be wrong: the maintainer is the authority. Plan: `plans/forges.md` (Git-eze-plans).

- **Views, the command line and AI features talk to `forge::Forge` only**, never to a backend module
  (`forge::github::Gh`) directly. Reason: a second provider must not mean editing every view (maintainer,
  2026-12-15). A backend's own sign-in and account code may still be called by the account and sign-in views.
- **The UI asks `Capabilities`, never `ForgeKind`**, to decide what to show. Missing means hidden, or greyed with
  the reason. Reason: the UI must not grow a `match` per provider.
- **Each backend runs its provider's official CLI through `Runner`**: argument vectors, logged, `Mode::Background`
  for reads (never prompting), `Mode::User` for actions, user text as a file. Same rules as `rulebook/git-integration.md`.
- **Machine output only.** A CLI command with no JSON (or other machine) output is not used; the feature is marked
  unsupported in that backend's capabilities instead.
- **Neutral types** live in `forge::types` and use the glossary's words (change request, check run). A backend's
  parser fills them; a field it lacks stays empty.
- **Tests never reach a real provider**: fixtures and fake CLIs only (`forge::github::fake::FakeGh`).
- **App updates stay on GitHub** (`src/updates/` keeps using `gh` directly), whichever provider a repo uses.
- **Plain git is a first-class backend** (`ForgeKind::Plain`, `NoForge`): no remote, a folder or `file://`
  remote, or a git server with no provider. It runs no provider command, declares no capabilities, and every view
  works with it without an error or a "sign in" prompt (maintainer, D2 / F5, 2026-12-15).
- **The provider is chosen per remote from its URL host** (`forge::detect`); a backend that needs `owner/name` and
  cannot read one falls back to plain git rather than guessing.
- **Per-host overrides** live in `Settings::forge_hosts` (`[forge_hosts] "host" = "github" | "plain"`), edited as
  text in Settings, Advanced, "Provider per host"; an override beats the known hosts. The Repository group shows
  each remote's provider ("Provider per remote"). Changing an override re-reads every open repo's forges.
- **Accounts per provider**: a backend's extra accounts live in `<data>/forge-accounts/<backend>/<n>`, passed by that
  CLI's config variable (`forge::accounts::config_env`). The old `gh-accounts/<n>` folders are moved once at the
  app's start (`forge::accounts::migrate_and_save`), and saved choices are rewritten to follow; the command line
  does not migrate (a choice still pointing at an old folder keeps working). Each account carries its `ForgeKind`,
  and the switcher shows it. The minimum token permissions are one pure table per backend
  (`forge::accounts::minimum_permissions`).
