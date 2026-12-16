//! Soft shades on the edges of a clipped area, shown only while content is hidden past that edge
//! (maintainer, 2026-12-15). The colour is the theme's `overlay` token.

use gpui_kit::component::Theme;
use gpui_kit::*;

use crate::ui::zoom::px;

/// How wide an edge shade is.
pub const SHADE: f32 = 18.;

fn shade(from_left: bool, theme: &Theme) -> Div {
    let (solid, clear) = (theme.overlay, theme.overlay.opacity(0.));
    let (a, b) = if from_left {
        (solid, clear)
    } else {
        (clear, solid)
    };
    div()
        .absolute()
        .top_0()
        .h_full()
        .w(px(SHADE))
        .bg(linear_gradient(
            90.,
            linear_color_stop(a, 0.),
            linear_color_stop(b, 1.),
        ))
}

/// The left and right shades for an area whose content is hidden to the `left` and/or `right`.
/// Place them as children of a `relative` box over the area.
pub fn shades(left: bool, right: bool, theme: &Theme) -> Vec<AnyElement> {
    let mut out = Vec::new();
    if left {
        out.push(shade(true, theme).left_0().into_any_element());
    }
    if right {
        out.push(shade(false, theme).right_0().into_any_element());
    }
    out
}
