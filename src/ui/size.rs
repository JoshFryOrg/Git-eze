//! Button size tokens, tied to the font size (a rem is the theme's font size, which zoom scales),
//! so a button grows with a bigger or taller font instead of clipping it (maintainer, 2026-12-15).
//! gpui-kit's own sizes are fixed heights; these replace them with padding and a minimum height.

use gpui_kit::{Styled, rems};

// Sizes for buttons and the bars that hold controls. A call site never gives a control a fixed
// height (`ui::scan`).

/// A regular button: about 0.5em by 1em of padding, at least 2.25em tall. Commit and every
/// labelled button in a panel, dialog, page or banner.
pub fn regular<B: Styled>(b: B) -> B {
    b.h_auto().min_h(rems(2.25)).px(rems(1.)).py(rems(0.5))
}

/// A one-line text field beside a regular button (the clone dialog's Save in and Choose…):
/// the same minimum height, so the pair lines up. The kit's own input height is fixed.
pub fn field<B: Styled>(b: B) -> B {
    b.h_auto().min_h(rems(2.25))
}

/// A small button: about 0.35em by 0.75em of padding (list headers, inline actions).
pub fn small<B: Styled>(b: B) -> B {
    b.h_auto().min_h(rems(1.6)).px(rems(0.75)).py(rems(0.35))
}

/// A strip of tabs (the window's tab bar): about 2.3em.
pub fn tab_bar<B: Styled>(b: B) -> B {
    b.h(rems(2.3))
}

/// The mark in the tab bar where a dragged tab will land: about 1.45em.
pub fn landing_mark<B: Styled>(b: B) -> B {
    b.h(rems(1.45))
}

/// One tab, and a header row in a list (a sidebar section, the graph's column header): about
/// 1.85em.
pub fn header_row<B: Styled>(b: B) -> B {
    b.h(rems(1.85))
}

/// A pane's title bar (the diff's and an explore view's): about 2.55em.
pub fn pane_header<B: Styled>(b: B) -> B {
    b.h(rems(2.55))
}

/// A dense list row (blame lines): about 1.45em.
pub fn dense_row<B: Styled>(b: B) -> B {
    b.h(rems(1.45))
}

/// A diff line's height, in rems.
pub const DIFF_ROW: f32 = 1.35;

/// A diff row (a line, or a hunk divider holding small buttons): 1.35em, so every row of the
/// virtualised list is the same and a screen holds as many lines as other diff tools (1.6em
/// showed a third fewer, reported 2026-12-17).
pub fn diff_row<B: Styled>(b: B) -> B {
    b.h(rems(DIFF_ROW))
}

/// A diff row whose text wraps: as tall as [`diff_row`] per line of it.
pub fn diff_row_wrapped<B: Styled>(b: B) -> B {
    b.min_h(rems(DIFF_ROW)).line_height(rems(DIFF_ROW))
}

/// The gap between buttons in a row: 0.5em.
pub fn gap<B: Styled>(b: B) -> B {
    b.gap(rems(0.5))
}

// Spacing: gaps and padding use the four steps of the scale, `_1` to `_4` (0.25, 0.5, 0.75 and
// 1em), and `_0`. Half steps (`_0p5`, `_1p5`), larger steps and literal pixel padding are not
// used in views (`ui::scan`); a length that follows content (a tree's indent) is computed.

/// The corner radius tokens. A view rounds a corner only through these (`ui::scan`); a circle is
/// `rounded_full`, a shape rather than a radius.
pub trait Radius: Styled + Sized {
    /// A row, a chip, a badge, a small inline box: about 2px.
    fn radius_row(self) -> Self {
        self.rounded_sm()
    }
    /// A card, a panel, a callout, a pill: about 6px.
    fn radius_box(self) -> Self {
        self.rounded_md()
    }
    /// A floating sheet or popover drawn over the window: about 8px.
    fn radius_overlay(self) -> Self {
        self.rounded_lg()
    }
}

impl<T: Styled> Radius for T {}
