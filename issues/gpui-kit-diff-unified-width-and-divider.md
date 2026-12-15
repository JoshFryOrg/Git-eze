# gpui-kit Diff: unified rows stop at the longest line; the simple hunk divider cannot be seen

**Seen:** 2026-12-15, gpui-kit 1.0 (gpui-component 1.0.0, `src/diff/mod.rs`).

1. **Unified tints stop short.** In `DiffMode::Unified` the file header and every line tint end at the longest
   line, not at the pane's right edge, even with `.size_full()` on the `Diff`. Split mode fills the pane. The kit
   computes `content_width().max(viewport_width)` (around line 672), so the recorded viewport looks too narrow in
   unified mode; we did not find why.
2. **The simple divider is nearly invisible.** `DiffHunkSeparator::Simple` draws a 4px row in
   `theme.muted.opacity(0.35)` (around line 1222). In our themes `muted.background` is the panel colour, so the band
   is a shade or two away from the background. There is no option or theme key for the divider's colour or
   height.

**Reproduce:** open any file with two hunks in the diff pane, Unified (`Diff::new(&state).hunk_separator(
DiffHunkSeparator::Simple).size_full()`): the tints end where `row 30` ends (screenshot `a13` of the 2026-12-15
visual pass), and the band between the hunks is hard to find.

**Workaround in place:** none. Candidates, both look changes for the maintainer (plan `simple-by-default.md`, D2):
`soft_wrap(true)` (wrapped rows take the viewport width, so tints reach the edge; long lines wrap instead of
scrolling) and a stronger `muted.background` in `assets/themes/generate.py` (also changes inline code and the
empty-state circle).

**Upstream report:** to file (unified rows at least the viewport width; a theme key or option for the divider).
**Drop when:** gpui-kit fills unified rows to the pane and lets the divider take a visible colour.
