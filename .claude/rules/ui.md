---
paths:
  - "src/ui/**"
  - "src/app/**"
---

Touching the UI: read `rulebook/ui.md` and the `git-eze-ui-and-layout` skill first.

- Words go in `locales/en/main.ftl`, named in `src/ui/strings.rs` (whole sentences, `msg!`); colours come from `cx.theme()`; both themes must work.
- Git, provider and network calls are awaited in `cx.spawn` (they are `async fn`s); `background_spawn` is for
  CPU or disk work only, listed in `ui::background_work`. Writes go through `Tab::run_write`.
- The diff component clears its own line selection on any click: use the workspace's `line_selection`.
