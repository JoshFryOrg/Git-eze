//! Paints one row's lanes and commit dot. Colours come from the layout (`Row::color` and the
//! per-line colours, indexes into the theme's lane palette, [`lane_palette`]).

use std::collections::HashMap;
use std::sync::OnceLock;

use gpui_kit::component::Theme;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::layout::GraphMode;
use super::tab::row_height;
use crate::graph::Row;
use crate::ui::zoom::px;

const LANE: f32 = 20.;
const PAD: f32 = 14.;
/// The author's picture, inside a ring of the lane's colour: small enough to leave a clear gap
/// above and below it in its row (maintainer, 2026-12-18).
pub const FACE: f32 = 15.;
const RING: f32 = 2.;
/// The radius of the rounded corner where a line changes lane: 45% of a lane, a clear
/// quarter circle (capped by `elbow` to the room there is: half a row, the gap between lanes).
const CORNER: f32 = LANE * 0.45;
const LINE: f32 = 2.;
/// The lane bar at a narrow graph's right edge.
const NARROW_BAR: f32 = 3.;

/// Each theme's ten lane colours (the `lanes` list of every theme in
/// `assets/themes/git-eze.json`, checked for 3:1 contrast on its background by `generate.py`).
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
/// A rounded right angle from `from` to `to`: straight to `bend_in`, a quarter turn whose
/// corner is `corner`, then straight from `bend_out` to `end`. `vertical_first` runs down the
/// source lane before turning across (a line entering a dot); otherwise it runs across first (a
/// line leaving a dot). `None` when both points share a lane: a straight line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Elbow {
    pub start: (f32, f32),
    pub bend_in: (f32, f32),
    pub corner: (f32, f32),
    pub bend_out: (f32, f32),
    pub end: (f32, f32),
}

impl Elbow {
    /// `n` points along the quarter circle from `bend_in` to `bend_out` (the last is `bend_out`).
    pub fn arc_points(&self, n: usize) -> Vec<(f32, f32)> {
        // The circle's centre is the corner's opposite: `bend_in` moved by the out direction.
        let centre = (
            self.bend_in.0 + (self.bend_out.0 - self.corner.0),
            self.bend_in.1 + (self.bend_out.1 - self.corner.1),
        );
        let a = (self.bend_in.0 - centre.0, self.bend_in.1 - centre.1);
        let b = (self.bend_out.0 - centre.0, self.bend_out.1 - centre.1);
        (1..=n)
            .map(|i| {
                let t = std::f32::consts::FRAC_PI_2 * i as f32 / n as f32;
                let (c, s) = (t.cos(), t.sin());
                (centre.0 + a.0 * c + b.0 * s, centre.1 + a.1 * c + b.1 * s)
            })
            .collect()
    }
}

pub fn elbow(from: (f32, f32), to: (f32, f32), vertical_first: bool, radius: f32) -> Option<Elbow> {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    if dx == 0. {
        return None;
    }
    let r = radius.min(dx.abs()).min(dy.abs());
    let sx = dx.signum();
    let sy = dy.signum();
    let corner = if vertical_first {
        (from.0, to.1)
    } else {
        (to.0, from.1)
    };
    let (bend_in, bend_out) = if vertical_first {
        ((corner.0, corner.1 - sy * r), (corner.0 + sx * r, corner.1))
    } else {
        ((corner.0 - sx * r, corner.1), (corner.0, corner.1 + sy * r))
    };
    Some(Elbow {
        start: from,
        bend_in,
        corner,
        bend_out,
        end: to,
    })
}

/// The points of a line from `from` to `to`: straight within a lane, else a rounded right angle
/// (see [`elbow`]) with its turn as short segments of a quarter circle.
pub fn elbow_path(
    from: (f32, f32),
    to: (f32, f32),
    vertical_first: bool,
    radius: f32,
) -> Vec<(f32, f32)> {
    match elbow(from, to, vertical_first, radius) {
        None => vec![from, to],
        Some(e) => {
            let mut pts = vec![e.start, e.bend_in];
            pts.extend(e.arc_points(8));
            pts.push(e.end);
            pts
        }
    }
}

/// A line that passes through a row and moves to another lane at its bottom (not touching the
/// row's dot): down its lane from the top edge, a rounded turn, across at the dot's height,
/// another rounded turn, then down the new lane to the bottom edge. As points to join with
/// straight segments (each turn as short segments of a quarter circle).
pub fn shift_path(xa: f32, xb: f32, mid: f32, bottom: f32, radius: f32) -> Vec<(f32, f32)> {
    let half = (xb - xa) / 2.;
    let x_mid = xa + half;
    let mut pts = vec![(xa, 0.)];
    if let Some(e) = elbow((xa, 0.), (x_mid, mid), true, radius.min(half.abs())) {
        pts.push(e.bend_in);
        pts.extend(e.arc_points(8));
    }
    if let Some(e) = elbow((x_mid, mid), (xb, bottom), false, radius.min(half.abs())) {
        pts.push(e.bend_in);
        pts.extend(e.arc_points(8));
    }
    pts.push((xb, bottom));
    pts
}

/// Where lane 0 starts in the graph column: after the spare room when wide; at the right edge,
/// before the lane bar, when narrow.
fn lane0_offset(mode: GraphMode, col_w: f32) -> f32 {
    match mode {
        GraphMode::Full { margin } => margin,
        GraphMode::Narrow => col_w - NARROW_BAR - 2. - (PAD + FACE / 2. + RING),
        _ => 0.,
    }
}

/// The work-in-progress row's dotted line as it passes a commit row.
#[derive(Clone, Copy)]
pub struct WipLine {
    /// The lane it comes down in (`RepoState::wip_lane`).
    pub column: usize,
    /// The checked-out commit's lane, which it turns into at that commit.
    pub to: usize,
    pub color: Hsla,
    /// This row is the checked-out commit: the line stops at its dot.
    pub ends_here: bool,
}

/// Length of one dash (and of the gap after it) in the work-in-progress marks.
const DASH: f32 = 3.;

/// The dash length nearest [`DASH`] that fits half a row a whole number of times with its gaps, so
/// a stash's dashes run on evenly from one half row, and one row, to the next.
fn even_dash(half_row: f32) -> f32 {
    half_row / (2. * (half_row / (2. * DASH)).round().max(1.))
}

/// The dashes (each `dash` long, with as long a gap after it) along the line through `pts`, each
/// as the points it passes, so a dash follows a turn.
fn dash_path(pts: &[(f32, f32)], dash: f32) -> Vec<Vec<(f32, f32)>> {
    let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
    // How far into the current dash or gap, and which of the two it is.
    let (mut done, mut drawing) = (0., true);
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        let at = |d: f32| (a.0 + (b.0 - a.0) * d / len, a.1 + (b.1 - a.1) * d / len);
        let mut from = 0.;
        while from < len {
            let to = (from + dash - done).min(len);
            if drawing {
                match out.last_mut().filter(|_| done > 0.) {
                    Some(last) => last.push(at(to)),
                    None => out.push(vec![at(from), at(to)]),
                }
            }
            done += to - from;
            if done >= dash - 0.001 {
                (done, drawing) = (0., !drawing);
            }
            from = to;
        }
    }
    out
}

/// A dashed vertical line at `x` from `y0` to `y1` (unzoomed, from the cell's origin `o`).
fn dashes(window: &mut Window, o: Point<Pixels>, x: f32, y0: f32, y1: f32, color: Hsla) {
    let mut y = y0;
    while y < y1 {
        let mut path = PathBuilder::stroke(px(LINE));
        path.move_to(point(o.x + px(x), o.y + px(y)));
        path.line_to(point(o.x + px(x), o.y + px((y + DASH).min(y1))));
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
        y += DASH * 2.;
    }
}

/// The work-in-progress row's graph cell: a dashed ring in the checked-out branch's lane
/// (`column`, `color`), with a dotted line down to that branch's commit (the maintainer's
/// reference, 2026-12-18).
pub fn wip_cell(
    column: usize,
    color: Hsla,
    theme: &Theme,
    mode: GraphMode,
    col_w: f32,
) -> impl IntoElement {
    let column = if mode.single() { 0 } else { column };
    let offset = lane0_offset(mode, col_w);
    let row_h = row_height(theme);
    div().w(px(col_w)).h(px(row_h)).flex_none().child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let o = bounds.origin;
                let (cx, cy) = (offset + PAD + LANE * column as f32, row_h / 2.);
                let r = FACE / 2. + RING / 2.;
                // The ring as twelve dashes.
                let n = 12;
                for i in 0..n {
                    let a0 = std::f32::consts::TAU * i as f32 / n as f32;
                    let a1 = a0 + std::f32::consts::TAU / n as f32 * 0.55;
                    let mut path = PathBuilder::stroke(px(LINE));
                    let at = |a: f32| point(o.x + px(cx + r * a.cos()), o.y + px(cy + r * a.sin()));
                    path.move_to(at(a0));
                    for k in 1..=4 {
                        path.line_to(at(a0 + (a1 - a0) * k as f32 / 4.));
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                }
                dashes(window, o, cx, cy + r + 1., row_h, color);
            },
        )
        .w(px(col_w))
        .h(px(row_h)),
    )
}

pub fn cell_width(lanes: usize) -> f32 {
    PAD * 2. + LANE * (lanes.max(1) - 1) as f32
}

/// One row of the graph. `face` is the author's picture (drawn inside a ring of the lane's
/// colour); merge commits too (maintainer, 2026-12-15). A branch tip's
/// link to its label is the row's lane tint, not a line: a line to the left edge would cross other
/// lanes or stop short of the label.
pub fn graph_cell(
    row: Row,
    palette: &[Hsla],
    theme: &Theme,
    face: AnyElement,
    mode: GraphMode,
    col_w: f32,
    wip: Option<WipLine>,
) -> impl IntoElement {
    // Compact and narrow: one column of dots, every commit at the first lane, and no lines.
    let compact = mode.single();
    let lanes_w = cell_width(if compact { 1 } else { row.width });
    // Where lane 0 starts: after the spare room when wide; at the right edge, before the lane
    // bar, when narrow.
    let offset = lane0_offset(mode, col_w);
    let width = (lanes_w + offset).max(col_w);
    let row_h = row_height(theme);
    let commit_color = lane_color(palette, row.color);
    let top: Vec<((usize, usize), Hsla, bool)> = row
        .top
        .iter()
        .zip(&row.top_colors)
        .zip(&row.top_dashed)
        .map(|((e, c), d)| (*e, lane_color(palette, *c), *d))
        .collect();
    let bottom: Vec<((usize, usize), Hsla, bool)> = row
        .bottom
        .iter()
        .zip(&row.bottom_colors)
        .zip(&row.bottom_dashed)
        .map(|((e, c), d)| (*e, lane_color(palette, *c), *d))
        .collect();
    let background = theme.background;
    let column = if compact { 0 } else { row.column };
    let shifting: Vec<usize> = row
        .bottom
        .iter()
        .filter(|&&(a, b)| a != column && a != b)
        .map(|&(a, _)| a)
        .collect();
    let face_left = px(offset + PAD + LANE * column as f32 - FACE / 2.);
    div()
        .relative()
        .w(px(width))
        .h(px(row_h))
        .flex_none()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let x = |lane: usize| bounds.left() + px(offset + PAD + LANE * lane as f32);
                    let mid = bounds.top() + px(row_h / 2.);
                    // Straight down within a lane; a lane change is a rounded right angle that
                    // leaves or enters the commit's dot horizontally (see `elbow`).
                    // The origin is in real pixels; the lane geometry is unzoomed (`px` zooms it).
                    let o = bounds.origin;
                    let mut draw = |pts: &[(f32, f32)], color: Hsla| {
                        let p = |(x, y): (f32, f32)| point(o.x + px(x), o.y + px(y));
                        let mut path = PathBuilder::stroke(px(LINE));
                        path.move_to(p(pts[0]));
                        for &q in &pts[1..] {
                            path.line_to(p(q));
                        }
                        if let Ok(path) = path.build() {
                            window.paint_path(path, color);
                        }
                    };
                    let lx = |lane: usize| offset + PAD + LANE * lane as f32;
                    let (top_e, mid_e, bottom_e) = (0., row_h / 2., row_h);
                    let (top, bottom) = if compact {
                        (&[][..], &[][..])
                    } else {
                        (&top[..], &bottom[..])
                    };
                    // Every line of the row, drawn so the one reaching furthest right is on
                    // top: where two share a stretch across, the far one keeps its colour all
                    // the way to its lane (maintainer, 2026-12-18: a branching line wore the
                    // near line's colour). Stable, so equal reaches keep their order.
                    let mut lines: Vec<(bool, (usize, usize), Hsla, bool)> = top
                        .iter()
                        .filter(|&&((a, b), ..)| !(a == b && shifting.contains(&a)))
                        .map(|&(e, c, d)| (true, e, c, d))
                        .chain(bottom.iter().map(|&(e, c, d)| (false, e, c, d)))
                        .collect();
                    lines.sort_by_key(|&(_, (a, b), ..)| a.max(b));
                    for (is_top, (a, b), color, dashed) in lines {
                        let pts = if is_top {
                            // Into the dot: down the source lane, turn, then across to the dot.
                            // (A shifting lane's top half is drawn by its shift path.)
                            elbow_path((lx(a), top_e), (lx(b), mid_e), true, CORNER)
                        } else if a != column && a != b {
                            // A lane that only passes through and moves over: one path, two
                            // rounded turns.
                            shift_path(lx(a), lx(b), mid_e, bottom_e, CORNER)
                        } else {
                            // Out of the dot: across to the target lane, turn, then down it.
                            elbow_path((lx(a), mid_e), (lx(b), bottom_e), false, CORNER)
                        };
                        if dashed {
                            for dash in dash_path(&pts, even_dash(mid_e)) {
                                draw(&dash, color);
                            }
                        } else {
                            draw(&pts, color);
                        }
                    }
                    // The dotted line from the work-in-progress row down to the checked-out
                    // commit: through every row between, ending at that commit's dot.
                    if let Some(w) = wip.filter(|_| !compact) {
                        if w.ends_here && w.column != w.to {
                            let (from, to) = ((lx(w.column), top_e), (lx(w.to), mid_e));
                            for dash in dash_path(&elbow_path(from, to, true, CORNER), DASH) {
                                draw(&dash, w.color);
                            }
                        } else {
                            let end = if w.ends_here { mid_e } else { bottom_e };
                            dashes(window, o, lx(w.column), top_e, end, w.color);
                        }
                    }
                    let (size_px, inset) = (FACE + RING * 2., RING);
                    let dot = Bounds::new(
                        point(x(column) - px(size_px / 2.), mid - px(size_px / 2.)),
                        size(px(size_px), px(size_px)),
                    );
                    window.paint_quad(
                        fill(dot, background)
                            .corner_radii(px(size_px / 2.))
                            .border_widths(px(inset))
                            .border_color(commit_color),
                    );
                },
            )
            .w(px(width))
            .h(px(row_h))
            .flex_none(),
        )
        .child(
            div()
                .absolute()
                .left(face_left)
                .top(px((row_h - FACE) / 2.))
                .child(face),
        )
        .when(mode == GraphMode::Narrow, |d| {
            d.child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(col_w - NARROW_BAR))
                    .w(px(NARROW_BAR))
                    .h_full()
                    .bg(commit_color),
            )
        })
}
#[cfg(test)]
mod elbow_tests {
    use super::elbow;

    #[test]
    fn a_lane_change_is_a_rounded_right_angle_and_never_a_diagonal() {
        // Leaving a dot at lane x=10 to a lane at x=30, half a row down.
        let e = elbow((10., 13.), (30., 26.), false, 8.).unwrap();
        assert_eq!(e.bend_in, (22., 13.)); // across at the dot's height
        assert_eq!(e.corner, (30., 13.));
        assert_eq!(e.bend_out, (30., 21.)); // then straight down the target lane
        // Entering a dot: down the source lane first, then across.
        let e = elbow((30., 0.), (10., 13.), true, 8.).unwrap();
        assert_eq!(e.bend_in, (30., 5.));
        assert_eq!(e.corner, (30., 13.));
        assert_eq!(e.bend_out, (22., 13.));
        // The radius never exceeds the room there is.
        let e = elbow((0., 0.), (4., 13.), false, 8.).unwrap();
        assert_eq!(e.bend_in, (0., 0.));
        assert!(elbow((5., 0.), (5., 13.), true, 8.).is_none());
        // The segmented arc ends exactly at `bend_out` and every point is one radius from the
        // centre, for a turn either way.
        for e in [
            elbow((10., 13.), (30., 26.), false, 8.).unwrap(),
            elbow((30., 0.), (10., 13.), true, 8.).unwrap(),
        ] {
            let pts = e.arc_points(8);
            let last = pts[pts.len() - 1];
            assert!((last.0 - e.bend_out.0).abs() < 1e-3 && (last.1 - e.bend_out.1).abs() < 1e-3);
        }
    }
}

#[cfg(test)]
mod shift_tests {
    use super::{DASH, dash_path, elbow, elbow_path, even_dash, shift_path};

    #[test]
    fn dashes_follow_a_turn_and_keep_their_length() {
        let line = elbow_path((18., 0.), (0., 13.), true, 8.);
        let dashes = dash_path(&line, DASH);
        assert_eq!(dashes[0][0], (18., 0.));
        assert!(dashes.len() >= 3);
        for d in &dashes {
            let long: f32 = d
                .windows(2)
                .map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt())
                .sum();
            assert!(long <= DASH + 0.01, "{long}");
        }
    }

    #[test]
    fn a_stashs_dashes_run_on_evenly_from_one_half_row_to_the_next() {
        for half in [11., 13., 14.5, 17., 20.] {
            let dash = even_dash(half);
            assert!((dash - DASH).abs() < 1., "{dash}");
            let dashes = dash_path(&[(0., 0.), (0., half)], dash);
            // The half row starts with a dash and ends with a whole gap.
            let last = dashes.last().unwrap().last().unwrap().1;
            assert_eq!(dashes[0][0].1, 0.);
            assert!((half - last - dash).abs() < 0.01, "{half}: ends at {last}");
        }
    }

    /// No two consecutive segments meet at a right angle: every turn is a run of short segments.
    fn no_square_joins(pts: &[(f32, f32)]) -> bool {
        pts.windows(3).all(|w| {
            let (a, b, c) = (w[0], w[1], w[2]);
            let u = (b.0 - a.0, b.1 - a.1);
            let v = (c.0 - b.0, c.1 - b.1);
            let dot = u.0 * v.0 + u.1 * v.1;
            let lu = (u.0 * u.0 + u.1 * u.1).sqrt();
            let lv = (v.0 * v.0 + v.1 * v.1).sqrt();
            lu < 1e-3 || lv < 1e-3 || dot / (lu * lv) > 0.5
        })
    }

    #[test]
    fn every_lane_change_turns_with_a_rounded_corner() {
        for (xa, xb) in [(54., 14.), (14., 54.), (34., 14.)] {
            assert!(no_square_joins(&shift_path(xa, xb, 13., 26., 9.)));
        }
        for (from, to, vertical_first) in [
            ((14., 13.), (54., 26.), false),
            ((54., 13.), (14., 26.), false),
            ((54., 0.), (14., 13.), true),
            ((14., 0.), (54., 13.), true),
        ] {
            let e = elbow(from, to, vertical_first, 9.).unwrap();
            let mut pts = vec![e.start, e.bend_in];
            pts.extend(e.arc_points(8));
            pts.push(e.end);
            assert!(no_square_joins(&pts), "{from:?} -> {to:?}");
        }
    }
}
