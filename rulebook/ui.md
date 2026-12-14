# UI

Written by agents and can be wrong: the maintainer is the authority. Patterns and traps: the
`rustygit-ui-and-layout` skill.

- **GPUI through `gpui-kit` only** (`gpui_kit::component` for widgets). Use a `gpui-kit` component before writing
  one. Reason: one UI dependency, moved on purpose (see `rulebook/dependencies.md`).
- **No blocking work on the UI thread**: every git or network call runs in `cx.background_spawn`; writes go
  through `Workspace::run_write`, confirmations through `Workspace::confirm`. Reason: a slow repo or network must
  never freeze the window.
- **All user-visible words live in `src/ui/strings.rs`.** English only for now; one catalog so translation can be
  added later. Reason: the standard's i18n bar, adapted to a desktop app.
- **Dark theme by default, light available** (`theme = "dark" | "light"` in settings, `ThemeChoice`), maintainer's
  direction 2026-12-14. Colours come from the `Theme` (`cx.theme()`), never a literal colour in a view, so both
  themes work.
- **Familiar layout** (maintainer's direction, 2026-12-14): things sit where a long-time user of the reference
  client reaches for them (left panel sections, centre graph with a work-in-progress row, right panel for the
  selected commit or working tree, toolbar across the top, right-click menus), with the app's own name, colours,
  icons and artwork. Nothing is copied.
- **Consistency**: the same job uses the same component, word and behaviour everywhere; a pattern used twice
  becomes one shared function.
- **Keyboard**: every action reachable without a mouse; shortcuts bound in `ui::workspace::bind_keys`.
- **Accessibility**: focus visible, no meaning carried by colour alone, a confirmation for every destructive action.
- **A UI change is run and looked at** in both themes where it touches colour; say what was not checked.
