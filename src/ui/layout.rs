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
pub const COLUMN_MIN: f32 = 60.;
pub const COLUMN_MAX: f32 = 420.;
/// Below this right-panel width, a row of two buttons stacks them full width.
pub const BUTTON_ROW_MIN: f32 = 320.;
/// The thin strip between panels that the mouse drags.
pub const SPLITTER: f32 = 6.;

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

/// The graph columns to draw: the user's choice from the header menu (the message always shows).
/// Nothing is dropped for want of room (maintainer, 2026-12-15): when they do not fit, the whole
/// table scrolls sideways, see [`table_width`].
pub fn fit_columns(prefs: &LayoutPrefs) -> Vec<GraphColumn> {
    GraphColumn::ALL
        .into_iter()
        .filter(|c| *c == GraphColumn::Message || !prefs.hidden_columns.contains(c))
        .collect()
}

/// The narrowest the graph column can be dragged: one column of commit dots.
pub const GRAPH_MIN: f32 = 32.;

/// The graph column's width and whether it is compact: as wide as the lanes `needed`, or the
/// width the user dragged it to; narrower than the lanes need, the graph shows one column of
/// commit dots and no lines (maintainer, 2026-12-15).
pub fn graph_column(needed: f32, dragged: f32) -> (f32, bool) {
    if dragged <= 0. {
        (needed, false)
    } else {
        let w = dragged.max(GRAPH_MIN);
        (w, w < needed)
    }
}

/// The gap between graph columns and the table's end padding, as the header and rows draw them.
pub const COLUMN_GAP: f32 = 8.;
const TABLE_PAD: f32 = 16.;

/// How wide the graph table is drawn in `available` pixels: the room there is, or wider when the
/// columns at their widths (the message at [`MESSAGE_MIN`]) need more, which scrolls sideways.
pub fn table_width(available: f32, cols: &[GraphColumn], graph: f32, prefs: &LayoutPrefs) -> f32 {
    let need: f32 = cols
        .iter()
        .map(|c| match c {
            GraphColumn::Refs => prefs.refs_width,
            GraphColumn::Graph => graph,
            GraphColumn::Message => MESSAGE_MIN,
            GraphColumn::Author => prefs.author_width,
            GraphColumn::Date => prefs.date_width,
            GraphColumn::Sha => prefs.sha_width,
        })
        .sum::<f32>()
        + COLUMN_GAP * cols.len().saturating_sub(1) as f32
        + TABLE_PAD;
    available.max(need)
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
            Edge::Column(GraphColumn::Graph) => {
                (self.start_width + delta).clamp(GRAPH_MIN, COLUMN_MAX)
            }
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
            Edge::Column(GraphColumn::Graph) => prefs.graph_width = width,
            Edge::Column(GraphColumn::Sha) => prefs.sha_width = width,
            Edge::Column(GraphColumn::Message) => {}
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
    fn columns_are_never_dropped_the_table_scrolls_instead() {
        let prefs = LayoutPrefs::default();
        let cols = fit_columns(&prefs);
        assert_eq!(cols.len(), 6);
        let need = table_width(0., &cols, 40., &prefs);
        assert!(need > 600.);
        assert_eq!(table_width(2000., &cols, 40., &prefs), 2000.);
        assert_eq!(table_width(400., &cols, 40., &prefs), need);
        let hidden = LayoutPrefs {
            hidden_columns: vec![GraphColumn::Refs, GraphColumn::Message],
            ..LayoutPrefs::default()
        };
        assert!(fit_columns(&hidden).contains(&GraphColumn::Message));
        assert!(!fit_columns(&hidden).contains(&GraphColumn::Refs));
    }

    #[test]
    fn a_graph_column_narrower_than_its_lanes_turns_compact() {
        assert_eq!(graph_column(88., 0.), (88., false));
        assert_eq!(graph_column(88., 120.), (120., false));
        assert_eq!(graph_column(88., 88.), (88., false));
        assert_eq!(graph_column(88., 60.), (60., true));
        assert_eq!(graph_column(88., 5.), (GRAPH_MIN, true));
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
