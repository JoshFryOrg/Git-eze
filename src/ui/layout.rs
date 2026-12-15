//! Layout tokens in one place: the window's breakpoints, panel width limits, and which graph
//! columns fit. Pure functions, so the responsive rules are tested without a window.
//!
//! Widths are in logical pixels of the window's content (what `Window::viewport_size` reports).

use crate::app::settings::{GraphColumn, LayoutPrefs};

/// The smallest window the app opens or can be resized to.
pub const MIN_WINDOW: (f32, f32) = (800., 560.);

/// Below this width the left panel folds to a rail of icons.
pub const NARROW: f32 = 1100.;
/// Below this width toolbar buttons show their icon only (the label is the tooltip).
pub const COMPACT: f32 = 1360.;

/// The folded left panel's width.
pub const RAIL: f32 = 44.;
pub const SIDEBAR_MIN: f32 = 180.;
pub const SIDEBAR_MAX: f32 = 480.;
pub const DETAIL_MIN: f32 = 260.;
pub const DETAIL_MAX: f32 = 720.;
/// The narrowest the centre (graph or diff) may get before side panels give way.
pub const CENTRE_MIN: f32 = 360.;
/// The commit message column never shrinks below this.
pub const MESSAGE_MIN: f32 = 220.;
pub const SHA_WIDTH: f32 = 72.;
pub const COLUMN_MIN: f32 = 60.;
pub const COLUMN_MAX: f32 = 420.;
/// The thin strip between panels that the mouse drags.
pub const SPLITTER: f32 = 5.;

/// How wide each part of the window is at a given window width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panels {
    /// The left panel's width (the rail's when folded).
    pub sidebar: f32,
    pub folded: bool,
    pub detail: f32,
    /// Toolbar buttons show labels.
    pub labels: bool,
}

/// Fits the remembered panel widths into a window `width` wide: a narrow window folds the left
/// panel, then side panels give way until the centre keeps [`CENTRE_MIN`].
pub fn panels(width: f32, prefs: &LayoutPrefs) -> Panels {
    let folded = prefs.sidebar_folded || width < NARROW;
    let mut sidebar = if folded {
        RAIL
    } else {
        prefs.sidebar_width.clamp(SIDEBAR_MIN, SIDEBAR_MAX)
    };
    let mut detail = prefs.detail_width.clamp(DETAIL_MIN, DETAIL_MAX);
    let over = sidebar + detail + CENTRE_MIN - width;
    if over > 0. {
        // The right panel gives way first, down to its minimum, then the left one.
        let d = over.min(detail - DETAIL_MIN);
        detail -= d;
        if !folded {
            sidebar = (sidebar - (over - d)).max(SIDEBAR_MIN);
        }
    }
    Panels {
        sidebar,
        folded,
        detail,
        labels: width >= COMPACT,
    }
}

/// The graph columns to draw in `available` pixels: the user's choice, then dropping the SHA, the
/// date and the author (in that order) while the message would get less than [`MESSAGE_MIN`].
pub fn fit_columns(available: f32, graph: f32, prefs: &LayoutPrefs) -> Vec<GraphColumn> {
    let mut cols: Vec<GraphColumn> = GraphColumn::ALL
        .into_iter()
        .filter(|c| *c == GraphColumn::Message || !prefs.hidden_columns.contains(c))
        .collect();
    let width_of = |c: &GraphColumn| match c {
        GraphColumn::Refs => prefs.refs_width,
        GraphColumn::Graph => graph,
        GraphColumn::Message => MESSAGE_MIN,
        GraphColumn::Author => prefs.author_width,
        GraphColumn::Date => prefs.date_width,
        GraphColumn::Sha => SHA_WIDTH,
    };
    for drop in [GraphColumn::Sha, GraphColumn::Date, GraphColumn::Author] {
        let total: f32 = cols.iter().map(width_of).sum();
        if total <= available {
            break;
        }
        cols.retain(|c| *c != drop);
    }
    cols
}

/// A panel or column edge being dragged: what it resizes, where the drag started and the width
/// then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splitter {
    pub edge: Edge,
    pub start_x: f32,
    pub start_width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Sidebar,
    Detail,
    Column(GraphColumn),
}

impl Splitter {
    /// The width after the pointer moved to `x`, kept within the edge's limits.
    pub fn width_at(&self, x: f32) -> f32 {
        let delta = x - self.start_x;
        match self.edge {
            Edge::Sidebar => (self.start_width + delta).clamp(SIDEBAR_MIN, SIDEBAR_MAX),
            // The right panel's edge is on its left: dragging left widens it.
            Edge::Detail => (self.start_width - delta).clamp(DETAIL_MIN, DETAIL_MAX),
            Edge::Column(_) => (self.start_width + delta).clamp(COLUMN_MIN, COLUMN_MAX),
        }
    }

    /// Writes the width into the remembered layout.
    pub fn apply(&self, width: f32, prefs: &mut LayoutPrefs) {
        match self.edge {
            Edge::Sidebar => prefs.sidebar_width = width,
            Edge::Detail => prefs.detail_width = width,
            Edge::Column(GraphColumn::Refs) => prefs.refs_width = width,
            Edge::Column(GraphColumn::Author) => prefs.author_width = width,
            Edge::Column(GraphColumn::Date) => prefs.date_width = width,
            Edge::Column(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_windows_fold_the_left_panel_and_shrink_the_right() {
        let prefs = LayoutPrefs::default();
        let wide = panels(1920., &prefs);
        assert!(!wide.folded && wide.labels);
        assert_eq!((wide.sidebar, wide.detail), (240., 320.));
        let laptop = panels(1280., &prefs);
        assert!(!laptop.folded && !laptop.labels);
        let small = panels(800., &prefs);
        assert!(small.folded);
        assert_eq!(small.sidebar, RAIL);
        assert!(small.sidebar + small.detail + CENTRE_MIN <= 800.);
        assert!(small.detail >= DETAIL_MIN);
    }

    #[test]
    fn columns_drop_sha_then_date_then_author() {
        let prefs = LayoutPrefs::default();
        let all = fit_columns(2000., 40., &prefs);
        assert_eq!(all.len(), 6);
        let no_sha = fit_columns(170. + 40. + MESSAGE_MIN + 110. + 100. + 10., 40., &prefs);
        assert!(!no_sha.contains(&GraphColumn::Sha) && no_sha.contains(&GraphColumn::Date));
        let tight = fit_columns(400., 40., &prefs);
        assert_eq!(
            tight,
            vec![GraphColumn::Refs, GraphColumn::Graph, GraphColumn::Message]
        );
        let hidden = LayoutPrefs {
            hidden_columns: vec![GraphColumn::Refs, GraphColumn::Message],
            ..LayoutPrefs::default()
        };
        assert!(fit_columns(2000., 40., &hidden).contains(&GraphColumn::Message));
        assert!(!fit_columns(2000., 40., &hidden).contains(&GraphColumn::Refs));
    }

    #[test]
    fn dragging_keeps_widths_within_limits() {
        let s = Splitter {
            edge: Edge::Detail,
            start_x: 1000.,
            start_width: 360.,
        };
        assert_eq!(s.width_at(900.), 460.);
        assert_eq!(s.width_at(2000.), DETAIL_MIN);
        let c = Splitter {
            edge: Edge::Column(GraphColumn::Author),
            start_x: 0.,
            start_width: 120.,
        };
        assert_eq!(c.width_at(-500.), COLUMN_MIN);
        let mut p = LayoutPrefs::default();
        c.apply(150., &mut p);
        assert_eq!(p.author_width, 150.);
    }
}
