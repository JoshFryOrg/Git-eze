//! Paints one row's lanes and commit dot. Colours come from the layout (`Row::color` and the
//! per-line colours, indexes into the theme's lane palette, [`lane_palette`]).

use std::collections::HashMap;
use std::sync::OnceLock;

use gpui_kit::component::Theme;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::workspace::ROW_HEIGHT;
use crate::graph::Row;

const LANE: f32 = 16.;
const PAD: f32 = 12.;
/// A merge commit's plain dot.
const DOT: f32 = 8.;
/// The author's picture, inside a ring of the lane's colour.
const FACE: f32 = 18.;
const RING: f32 = 2.;
const LINE: f32 = 2.;

/// Each theme's ten lane colours (the `lanes` list of every theme in
/// `assets/themes/rustygit.json`, checked for 3:1 contrast on its background by `generate.py`).
fn palettes() -> &'static HashMap<String, Vec<Hsla>> {
    static P: OnceLock<HashMap<String, Vec<Hsla>>> = OnceLock::new();
    P.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Set {
            themes: Vec<One>,
        }
        #[derive(serde::Deserialize)]
        struct One {
            name: String,
            #[serde(default)]
            lanes: Vec<String>,
        }
        let set: Set =
            serde_json::from_str(super::app_state::THEMES).unwrap_or(Set { themes: Vec::new() });
        set.themes
            .into_iter()
            .map(|t| {
                let colors = t.lanes.iter().filter_map(|h| hex(h)).collect();
                (t.name, colors)
            })
            .collect()
    })
}

fn hex(h: &str) -> Option<Hsla> {
    let v = u32::from_str_radix(h.trim_start_matches('#'), 16).ok()?;
    Some(rgb(v).into())
}

/// The lane palette of the current theme (the theme's chart colours when it has none).
pub fn lane_palette(theme: &Theme) -> Vec<Hsla> {
    match palettes().get(theme.theme_name().as_ref()) {
        Some(p) if !p.is_empty() => p.clone(),
        _ => vec![
            theme.chart_1,
            theme.chart_2,
            theme.chart_3,
            theme.chart_4,
            theme.chart_5,
        ],
    }
}

/// The colour for a layout colour index.
pub fn lane_color(palette: &[Hsla], color: u8) -> Hsla {
    palette[color as usize % palette.len()]
}

/// The graph cell's width for a row of `lanes` lanes.
pub fn cell_width(lanes: usize) -> f32 {
    PAD * 2. + LANE * (lanes.max(1) - 1) as f32
}

/// One row of the graph. `face` is the author's picture (drawn inside a ring of the lane's
/// colour); a merge commit gets a small plain dot instead. `tip` draws a short line from the cell's
/// left edge to the dot, joining the row's branch label to its commit.
pub fn graph_cell(
    row: Row,
    palette: &[Hsla],
    theme: &Theme,
    face: AnyElement,
    merge: bool,
    tip: bool,
) -> impl IntoElement {
    let width = cell_width(row.width);
    let commit_color = lane_color(palette, row.color);
    let top: Vec<((usize, usize), Hsla)> = row
        .top
        .iter()
        .zip(&row.top_colors)
        .map(|(e, c)| (*e, lane_color(palette, *c)))
        .collect();
    let bottom: Vec<((usize, usize), Hsla)> = row
        .bottom
        .iter()
        .zip(&row.bottom_colors)
        .map(|(e, c)| (*e, lane_color(palette, *c)))
        .collect();
    let background = theme.background;
    let column = row.column;
    let face_left = px(PAD + LANE * column as f32 - FACE / 2.);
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
                    let top_y = bounds.top();
                    let mid = bounds.top() + px(ROW_HEIGHT / 2.);
                    let bottom_y = bounds.top() + px(ROW_HEIGHT);
                    // Straight down within a lane; a smooth S-curve from one lane to another.
                    let mut line = |from: Point<Pixels>, to: Point<Pixels>, color: Hsla| {
                        let mut path = PathBuilder::stroke(px(LINE));
                        path.move_to(from);
                        if from.x == to.x {
                            path.line_to(to);
                        } else {
                            let half = (to.y - from.y) / 2.;
                            path.cubic_bezier_to(
                                to,
                                point(from.x, from.y + half),
                                point(to.x, to.y - half),
                            );
                        }
                        if let Ok(path) = path.build() {
                            window.paint_path(path, color);
                        }
                    };
                    for &((a, b), color) in &top {
                        line(point(x(a), top_y), point(x(b), mid), color);
                    }
                    for &((a, b), color) in &bottom {
                        line(point(x(a), mid), point(x(b), bottom_y), color);
                    }
                    if tip {
                        line(
                            point(bounds.left(), mid),
                            point(x(column), mid),
                            commit_color,
                        );
                    }
                    let (size_px, inset) = if merge {
                        (DOT, 0.)
                    } else {
                        (FACE + RING * 2., RING)
                    };
                    let dot = Bounds::new(
                        point(x(column) - px(size_px / 2.), mid - px(size_px / 2.)),
                        size(px(size_px), px(size_px)),
                    );
                    let quad = fill(dot, if merge { commit_color } else { background })
                        .corner_radii(px(size_px / 2.));
                    window.paint_quad(if merge {
                        quad
                    } else {
                        quad.border_widths(px(inset)).border_color(commit_color)
                    });
                },
            )
            .w(px(width))
            .h(px(ROW_HEIGHT))
            .flex_none(),
        )
        .when(!merge, |d| {
            d.child(
                div()
                    .absolute()
                    .left(face_left)
                    .top(px((ROW_HEIGHT - FACE) / 2.))
                    .child(face),
            )
        })
}
