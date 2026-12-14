---
paths:
  - "src/ui/**"
  - "src/app/**"
---

Touching the UI: read `rulebook/ui.md` and the `rustygit-ui-and-layout` skill first.

- Words go in `src/ui/strings.rs`; colours come from `cx.theme()`; both themes must work.
- Git and network work runs in `cx.background_spawn`; writes go through `Workspace::run_write`.
- The diff component clears its own line selection on any click: use the workspace's `line_selection`.
