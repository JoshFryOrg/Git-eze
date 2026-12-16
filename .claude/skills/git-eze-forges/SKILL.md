---
name: git-eze-forges
description: Use in Git-eze before changing src/forge/ (the Forge trait, a backend such as forge/github, plain git's NoForge, provider detection, per-host overrides, accounts per provider), before adding a provider backend (GitLab, Azure DevOps, Gitea), or when a view, CLI command or AI task needs change requests, checks or issues.
---

last-verified: 2026-12-16

# Providers (forges): the reasoning and how to add a backend

Rules: `rulebook/forges.md` (and `rulebook/git-integration.md` for Runner). Plan: `plans/forges.md` in the plans
repo. Words: `GLOSSARY.md` ("forge", "change request", "capabilities", "plain git").

## The shape

- `forge::Forge` is the one interface views, the CLI and AI use. `forge::Target` holds what reaching one provider
  repository needs (kind, CLI path, folder, log, `owner/name`, account folder) and `open()`s the backend.
- `forge::ForgeKind` lists backends; `capabilities()` says what each does. The UI asks capabilities, never the kind
  (exception: a word to show, `ui::workspace::github::forge_name`).
- `forge::detect(url, overrides)` picks the backend from a remote URL; `Settings::forge_hosts` overrides per host.
  `RepoState::forge` is origin's, `RepoState::remote_forges` every remote's.
- Plain git (`ForgeKind::Plain`, `NoForge`) runs nothing and declares nothing. The refresh skips it entirely.
- Neutral types (`forge::types`) are today re-exports of GitHub's parsed structs under neutral names. Expect them to
  become own structs when the second real backend (GitLab) lands: the plan says the trait is not stable until then.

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

## Traps

- `ForgeKind` serialises with explicit names (`github`, `plain`); `rename_all = "kebab-case"` alone would write
  `git-hub`.
- `forge::problem` still reads gh's phrases; a new backend's sign-in and rate-limit phrases go there (or become a
  trait method) when it lands.
- The sign-in dialog and token flow are still GitHub's own (`forge::github::{signin_flow, token_login}`); only the
  account folders, the account's kind and the permission table are per backend so far.
- App updates use `gh` directly (`src/updates/`), on purpose: they are the app's own releases.
