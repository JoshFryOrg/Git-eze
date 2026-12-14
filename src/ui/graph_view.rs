//! Paints one row's lanes and commit dot.

use gpui_kit::component::Theme;
use gpui_kit::*;

use super::workspace::ROW_HEIGHT;
use crate::graph::Row;

const LANE: f32 = 14.;
const PAD: f32 = 10.;
const DOT: f32 = 8.;
const FACE: f32 = 18.;

/// Lane colours, cycled by lane index.
fn lane_color(theme: &Theme, lane: usize) -> Hsla {
    [
        theme.chart_1,
        theme.chart_2,
        theme.chart_3,
        theme.chart_4,
        theme.chart_5,
    ][lane % 5]
}

pub fn graph_cell(row: Row, theme: &Theme, face: AnyElement) -> impl IntoElement {
    let width = PAD * 2. + LANE * (row.width.max(1) - 1) as f32;
    let colors: Vec<Hsla> = (0..row.width.max(row.column + 1))
        .map(|l| lane_color(theme, l))
        .collect();
    let ring = theme.background;
    let face_left = px(PAD + LANE * row.column as f32 - FACE / 2.);
    div()
        .relative()
        .w(px(width))
        .h(px(ROW_HEIGHT))
        .flex_none()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let x = |lane: usize| bounds.left() + px(PAD + LANE * lane as f32);
                    let top = bounds.top();
                    let mid = bounds.top() + px(ROW_HEIGHT / 2.);
                    let bottom = bounds.top() + px(ROW_HEIGHT);
                    let mut line = |from: Point<Pixels>, to: Point<Pixels>, color: Hsla| {
                        let mut path = PathBuilder::stroke(px(1.6));
                        path.move_to(from);
                        path.line_to(to);
                        if let Ok(path) = path.build() {
                            window.paint_path(path, color);
                        }
                    };
                    for &(a, b) in &row.top {
                        line(
                            point(x(a), top),
                            point(x(b), mid),
                            colors[a.max(b).min(colors.len() - 1)],
                        );
                    }
                    for &(a, b) in &row.bottom {
                        line(
                            point(x(a), mid),
                            point(x(b), bottom),
                            colors[a.max(b).min(colors.len() - 1)],
                        );
                    }
                    let dot = Bounds::new(
                        point(x(row.column) - px(DOT / 2.), mid - px(DOT / 2.)),
                        size(px(DOT), px(DOT)),
                    );
                    window.paint_quad(
                        fill(dot, colors[row.column.min(colors.len() - 1)])
                            .corner_radii(px(DOT / 2.))
                            .border_widths(px(1.5))
                            .border_color(ring),
                    );
                },
            )
            .w(px(width))
            .h(px(ROW_HEIGHT))
            .flex_none(),
        )
        // The author's picture sits on the commit's dot.
        .child(
            div()
                .absolute()
                .left(face_left)
                .top(px((ROW_HEIGHT - FACE) / 2.))
                .child(face),
        )
}
