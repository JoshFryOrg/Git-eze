//! Button size tokens, tied to the font size (a rem is the theme's font size, which zoom scales),
//! so a button grows with a bigger or taller font instead of clipping it (maintainer, 2026-12-15).
//! gpui-kit's own sizes are fixed heights; these replace them with padding and a minimum height.

use gpui_kit::{Styled, rems};

/// A regular button: about 0.5em by 1em of padding, at least 2.25em tall. Commit and every
/// labelled button in a panel, dialog, page or banner.
pub fn regular<B: Styled>(b: B) -> B {
    b.h_auto().min_h(rems(2.25)).px(rems(1.)).py(rems(0.5))
}

/// A small button: about 0.35em by 0.75em of padding (list headers, inline actions).
pub fn small<B: Styled>(b: B) -> B {
    b.h_auto().min_h(rems(1.6)).px(rems(0.75)).py(rems(0.35))
}

/// The gap between buttons in a row: 0.5em.
pub fn gap<B: Styled>(b: B) -> B {
    b.gap(rems(0.5))
}
