# gpui-kit Button ignores a caller's cursor

**Seen:** 2026-12-15, gpui-kit 1.0 (gpui-component 1.0.0, `src/button/button.rs` around line 725).

`Button::render` calls `.cursor_default()` on its root after applying the caller's style refinement, and only
link and text variants get `.cursor_pointer()`. So `Button::new(..).cursor_pointer()` has no effect, and the
maintainer's rule "every clickable element shows the pointer" (2026-12-15) cannot be met for buttons from our
side.

**Reproduce:** any `Button::new("x").label("x").cursor_pointer()`; hover it: the arrow cursor shows.

**Workaround in place:** none for buttons; our own clickable `div`s set `.cursor_pointer()`.

**Upstream report:** to file (an option such as `Button::cursor(...)`, or applying the caller's cursor last).
**Drop when:** gpui-kit lets a Button take the pointer cursor.
