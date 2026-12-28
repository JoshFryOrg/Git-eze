//! Layout tokens in one place: the window's breakpoints, panel width limits, and which graph
//! columns fit. Pure functions, so the responsive rules are tested without a window.
//!
//! Widths are in logical pixels of the window's content (what `Window::viewport_size` reports).

use crate::app::settings::{GraphColumn, LayoutPrefs};

/// The smallest window the app opens or can be resized to.
pub const MIN_WINDOW: (f32, f32) = (800., 560.);

/// A video's progress bar's height.
pub const PROGRESS_BAR: f32 = 6.;
/// The bar above the graph (search, filter, views, progress), in rems: an icon button (1.6) and a
/// little air, tall enough for a small labelled button so its height never changes.
pub const GRAPH_BAR_H: f32 = 2.2;
/// The least height, in rems, of a row that can show a small button (hover, permission or
/// loaded data): the button's own height, so its coming never makes the row taller
/// (maintainer, 2026-12-21).
pub const ROW_BUTTON_H: f32 = 1.6;
/// The floating progress notice: its gap below the top of the panes, its widest, and the widest
/// of git's progress line inside it.
pub const TOAST_INSET: f32 = 8.;
/// A toolbar button's "something waits" dot (Updates): its size and its inset from the corner.
pub const BADGE_DOT: f32 = 9.;
/// A tab's dot for uncommitted changes.
pub const TAB_DOT: f32 = 6.;
/// A Settings row's text field or dropdown.
pub const SETTING_FIELD_W: f32 = 240.;
/// The share of the centre the graph keeps above a file being resolved (the rest is the
/// conflict's cards and editor).
pub const CONFLICT_GRAPH_SHARE: f32 = 0.3;
/// The vertical scrollbar of a list over `handle`, laid over its (relative) pane and ending above the
/// sideways scrollbar's strip when there is one: the kit scrolls by the bar's own height, so one
/// running into the strip stops short of the last row.
pub fn above_strip<H>(strip: bool, handle: &H) -> gpui_kit::Div
where
    H: gpui_kit::component::scroll::ScrollbarHandle + Clone,
{
    use gpui_kit::component::scroll::ScrollableElement as _;
    use gpui_kit::prelude::*;

    use crate::ui::zoom::px;
    let below = if strip { SCROLLBAR_STRIP } else { 0. };
    gpui_kit::div()
        .absolute()
        .inset_0()
        .bottom(px(below))
        .vertical_scrollbar(handle)
}

/// The diff's overview strip: its width, and its gap from the pane's right and bottom edges
/// (the scrollbars' room).
pub const OVERVIEW_W: f32 = 8.;
/// The strip a sideways scrollbar gets under what it scrolls, so it never covers the last row.
pub const SCROLLBAR_STRIP: f32 = 16.;
pub const OVERVIEW_END: f32 = 12.;
/// The strip shows nothing when each row would get this much of its height or more: the whole
/// diff is then on screen (a diff row is taller than this).
pub const OVERVIEW_FITS: f32 = 14.;
pub const BADGE_DOT_INSET: f32 = 2.;
pub const TOAST_MAX_W: f32 = 640.;
pub const TOAST_LINE_W: f32 = 360.;
/// The bar on the selected graph row's left edge.
pub const SELECTED_BAR: f32 = 3.;
/// The command log's height.
pub const LOG_HEIGHT: f32 = 200.;
/// The terminal's least height, and what the graph or diff and the toolbar above keep.
pub const TERMINAL_MIN: f32 = 100.;
pub const TERMINAL_ABOVE: f32 = 260.;

/// The terminal's height in a window `room` high, from the height it was dragged to.
pub fn terminal_height(wanted: f32, room: f32) -> f32 {
    wanted
        .min(room - TERMINAL_ABOVE)
        .clamp(TERMINAL_MIN, f32::MAX)
}

/// An explore view's list (file history, blame) when the diff shows below it.
pub const EXPLORE_LIST_HEIGHT: f32 = 240.;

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
/// The branch labels' column keeps room for a label's marks (the tick, this computer, a remote)
/// beside the first letters of its name, and the "+N" after it.
pub const REFS_MIN: f32 = 100.;
pub const COLUMN_MAX: f32 = 420.;

/// A column's width fitted to its widest cell (`content`): that plus the cell's padding, within
/// the column limits.
pub fn fit_width(content: f32) -> f32 {
    (content.ceil() + COLUMN_GAP * 2.).clamp(COLUMN_MIN, COLUMN_MAX)
}
/// Below this right-panel width, a row of two buttons stacks them full width. At the default
/// panel width (320) "Stage all and commit" did not fit beside "Commit and push" and was clipped.
pub const BUTTON_ROW_MIN: f32 = 360.;
/// The kit's scrollbar track (`gpui_base::scrollbar`), the same at every zoom: all the graph
/// leaves free at its right edge.
pub const SCROLLBAR_W: f32 = 16.;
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
    GraphColumn::ordered(&prefs.column_order)
        .into_iter()
        .filter(|c| *c == GraphColumn::Message || !prefs.hidden_columns.contains(c))
        .collect()
}

/// The narrowest the graph column can be dragged: one dot and its lane bar.
pub const GRAPH_MIN: f32 = 24.;
/// Below this the graph is [`GraphMode::Narrow`]: about one dot plus padding.
pub const GRAPH_NARROW: f32 = 36.;
/// Below this the graph column's header shows its icon rather than the word, which would clip
/// to an ellipsis (a repository with one lane is narrower than "Graph").
pub const GRAPH_TITLE_MIN: f32 = 64.;

/// The widest the graph column makes itself (ten lanes), so a busy repository leaves room for the
/// messages. Dragging, or a double-click on the splitter, shows every lane.
pub const GRAPH_AUTO_MAX: f32 = 208.;

/// How the graph draws in its column as the column narrows (maintainer, 2026-12-15, taken from
/// the reference client's behaviour): lanes keep their spacing at every stage and never squash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GraphMode {
    /// Wider than the lanes: the extra room is a left margin before lane 0.
    Full { margin: f32 },
    /// Narrower than the lanes: lane 0 stays put, the right-hand lanes slide under the column's
    /// right edge, clipped and shaded.
    Clipped,
    /// Narrower than two lanes: every dot on one line, ringed in its lane colour, no edges.
    Compact,
    /// About one dot wide: the header becomes an icon, the dots sit at the right edge beside the
    /// message, each row with a thin lane bar.
    Narrow,
}

impl GraphMode {
    /// One column of dots and no edges.
    pub fn single(self) -> bool {
        matches!(self, GraphMode::Compact | GraphMode::Narrow)
    }
}

/// The graph column's width and mode: as wide as the lanes `needed` (all of them) up to
/// [`GRAPH_AUTO_MAX`], or the width the user dragged it to. `two_lanes` is the width two lanes
/// take, below which the graph is compact.
pub fn graph_column(needed: f32, two_lanes: f32, dragged: f32) -> (f32, GraphMode) {
    let w = if dragged <= 0. {
        needed.min(GRAPH_AUTO_MAX)
    } else {
        dragged.max(GRAPH_MIN)
    };
    let mode = if w >= needed {
        GraphMode::Full { margin: w - needed }
    } else if w >= two_lanes {
        GraphMode::Clipped
    } else if w >= GRAPH_NARROW {
        GraphMode::Compact
    } else {
        GraphMode::Narrow
    };
    (w, mode)
}

/// The width a double-click on the graph's splitter saves: every lane, or 0 (keep following the
/// lanes) while the column fits them all by itself.
pub fn graph_fit(needed: f32) -> f32 {
    if needed <= GRAPH_AUTO_MAX { 0. } else { needed }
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
    /// The width every lane of the graph takes, which its column can always be dragged to.
    pub lanes_width: f32,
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
                (self.start_width + delta).clamp(GRAPH_MIN, COLUMN_MAX.max(self.lanes_width))
            }
            Edge::Column(_) => (self.start_width + delta).clamp(COLUMN_MIN, COLUMN_MAX),
        }
    }

    /// Writes the width into the remembered layout.
    pub fn apply(&self, width: f32, prefs: &mut LayoutPrefs) {
        match self.edge {
            Edge::Sidebar => prefs.sidebar_width = width,
            Edge::Detail => prefs.detail_width = width,
            Edge::Column(GraphColumn::Refs) => prefs.refs_width = width.max(REFS_MIN),
            Edge::Column(GraphColumn::Author) => prefs.author_width = width,
            Edge::Column(GraphColumn::Date) => prefs.date_width = width,
            Edge::Column(GraphColumn::Graph) => prefs.graph_width = width,
            Edge::Column(GraphColumn::Sha) => prefs.sha_width = width,
            Edge::Column(GraphColumn::Message) => {}
        }
    }
}

/// The height of Settings, About's licence browser (the component list and its text).
pub const LICENCES_H: f32 = 440.;

/// Half the gap between two tinted graph rows: each row's tint is inset this much top and bottom.
pub const ROW_GAP: f32 = 1.;

/// The app icon at the start of the window bar.
pub const TITLE_ICON: f32 = 16.;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fitted_column_is_its_widest_cell_plus_padding_within_limits() {
        assert_eq!(fit_width(100.2), 117.);
        assert_eq!(fit_width(5.), COLUMN_MIN);
        assert_eq!(fit_width(900.), COLUMN_MAX);
    }

    #[test]
    fn the_terminal_leaves_room_above_it_and_never_vanishes() {
        assert_eq!(terminal_height(260., 900.), 260.);
        assert_eq!(terminal_height(2000., 900.), 640.);
        assert_eq!(terminal_height(10., 900.), TERMINAL_MIN);
        assert_eq!(terminal_height(260., 200.), TERMINAL_MIN);
    }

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
    fn the_graph_column_goes_through_four_stages_as_it_narrows() {
        use GraphMode::*;
        assert_eq!(graph_column(88., 48., 0.), (88., Full { margin: 0. }));
        assert_eq!(graph_column(88., 48., 120.), (120., Full { margin: 32. }));
        assert_eq!(graph_column(88., 48., 88.), (88., Full { margin: 0. }));
        assert_eq!(graph_column(88., 48., 60.), (60., Clipped));
        assert_eq!(graph_column(88., 48., 48.), (48., Clipped));
        assert_eq!(graph_column(88., 48., 40.), (40., Compact));
        assert_eq!(graph_column(88., 48., 30.), (30., Narrow));
        assert_eq!(graph_column(88., 48., 5.), (GRAPH_MIN, Narrow));
        assert!(Narrow.single() && Compact.single() && !Clipped.single());
    }

    /// Fourteen lanes, 288 wide: dragging past the automatic width shows more lanes, never an
    /// empty margin before the first one while others are still hidden.
    #[test]
    fn a_graph_wider_than_its_automatic_width_can_be_dragged_to_show_every_lane() {
        use GraphMode::*;
        assert_eq!(graph_column(288., 48., 0.), (GRAPH_AUTO_MAX, Clipped));
        assert_eq!(graph_column(288., 48., 230.), (230., Clipped));
        assert_eq!(graph_column(288., 48., 288.), (288., Full { margin: 0. }));
        assert_eq!(graph_column(288., 48., 300.), (300., Full { margin: 12. }));
        assert_eq!((graph_fit(88.), graph_fit(288.)), (0., 288.));
        let drag = |lanes_width| Splitter {
            edge: Edge::Column(GraphColumn::Graph),
            start_x: 0.,
            start_width: GRAPH_AUTO_MAX,
            lanes_width,
        };
        assert_eq!(drag(288.).width_at(2000.), COLUMN_MAX);
        assert_eq!(drag(828.).width_at(2000.), 828., "forty-one lanes");
        assert_eq!(drag(828.).width_at(-2000.), GRAPH_MIN);
    }

    #[test]
    fn dragging_keeps_widths_within_limits() {
        let s = Splitter {
            edge: Edge::Detail,
            start_x: 1000.,
            start_width: 360.,
            lanes_width: 0.,
        };
        assert_eq!(s.width_at(900.), 460.);
        assert_eq!(s.width_at(2000.), DETAIL_MIN);
        let c = Splitter {
            edge: Edge::Column(GraphColumn::Author),
            start_x: 0.,
            start_width: 120.,
            lanes_width: 0.,
        };
        assert_eq!(c.width_at(-500.), COLUMN_MIN);
        let mut p = LayoutPrefs::default();
        c.apply(150., &mut p);
        assert_eq!(p.author_width, 150.);
    }
}
