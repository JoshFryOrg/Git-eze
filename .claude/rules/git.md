---
paths:
  - "src/git/**"
  - "src/graph/**"
---

Touching the git layer: read `rulebook/git-integration.md` and the `rustygit-git-integration` skill first.

- Spawn only through `Runner`; argument vectors, paths after `--`, user text via `-F <file>`.
- Background reads are `Mode::Background`; only a user action is `Mode::User`.
- Parse machine formats only, in a pure function with fixture tests; tests use `git::repo::testutil` temp repos.
