# Contributing to Git-eze

Pull requests are welcome, whether you wrote the change, an AI agent wrote it, or both. Git-eze itself is built
by AI agents (see the README), so the same written rules apply to everyone.

## Before you start

- **Read [AGENTS.md](AGENTS.md)**, then the `rulebook/` file for the area you are changing (the map in
  AGENTS.md says which). If you use an AI agent, point it at AGENTS.md: Claude Code reads it through `CLAUDE.md`.
- **Something big?** Open an issue first, so we can agree on the direction before you build it.
- **Found a bug?** An issue with the steps to reproduce it, what you expected, and the command log
  (``Ctrl+` ``) helps most.

## The rules that matter most

- Git work runs the user's own `git`, GitHub work the user's own `gh`, through `Runner`, as argument vectors,
  logged. The app never stores a credential.
- Parse machine formats only (`-z`, `--porcelain=v2`, `--json`), each parser a pure function with fixture tests.
- No blocking work on the UI thread. All user-visible words in `locales/en/main.ftl`; colours from the theme.
- Tests never touch a real repository: use `git::repo::testutil`.
- MIT licensed, our own code only: never copy or translate code under a copyleft licence.
- Never name another Git client product in code, docs or commits.

## Translating

Git-eze speaks English only so far, and a translation by a native speaker is welcome. No Rust is needed beyond one line:

1. Copy `locales/en/main.ftl` to `locales/<code>/main.ftl` (`de`, `pl`, `pt-BR`) and translate what is after each `=`.
   The format is [Fluent](https://projectfluent.org/fluent/guide/): keep `{ $name }` as it is, put it where your
   language wants it, and give a `{ $n -> ... }` choice the plural forms your language has.
2. Add the language to `LANGUAGES` in `src/app/i18n.rs`.
3. Set `language = "<code>"` in `settings.toml` and look round the app. A message you leave out shows in English.

## Checks

Your pull request must pass, and you can run them first:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

CI also runs an [aislop](https://scanaislop.com) scan (telemetry off). A change to the UI needs a screenshot of
the running app in the pull request: run it with throwaway settings by setting `GIT_EZE_CONFIG_DIR`,
`GIT_EZE_CACHE_DIR` and `GIT_EZE_DATA_DIR` to an empty folder.

## Pull requests

- Target `develop`. `main` only receives releases.
- Fill in every section of the template, including whether AI tools wrote the change and which ones.
- Conventional commit messages (`fix(ui): ...`), with a body saying what changed and why.
- A new dependency needs its licence and its reason stated; `rulebook/dependencies.md` says how it is vetted.

By contributing you agree your contribution is licensed under the MIT licence of this project.
