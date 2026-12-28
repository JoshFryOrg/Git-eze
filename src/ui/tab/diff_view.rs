//! Git-eze's own diff view (D2 in `simple-by-default.md`): one virtualised list of same-height
//! rows, unified or split, built from `app::diff_rows`. Line-number gutters, added and removed
//! tints that fill the pane's width (past the end of a line and under sideways scrolling), a
//! divider before each hunk naming its lines with that hunk's buttons, changed words in a stronger
//! tint, line selection for staging and copying, and next / previous hunk keys. With "Wrap lines" on,
//! `diff_wrap` draws the same rows in a list that takes any height.
//!
//! Syntax colours come from `app::syntax` (syntect, as the editor) through each cell's `syntax`
//! stretches, drawn in the theme's `highlight.syntax` colours under the word and Find marks.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::scroll::ScrollbarAxis;

use super::*;
use crate::app::diff_rows::{self, Cell, DiffRows, Paint, Row, SplitRow};
use crate::app::text_pick::{TextAt, TextPick, word_at};
use crate::app::word_diff::Unit;
use crate::git::diff::Whitespace;
use crate::git::patch::LineKind;
use crate::ui::unusual::Pieces;
use crate::ui::zoom::px;

/// A line in the open diff: its hunk and its index in that hunk.
pub(super) type LineAt = (usize, usize);

/// Find matches by line, each with whether it is the current one.
type Found = HashMap<LineAt, Vec<(Range<usize>, bool)>>;

/// What is drawn over a line besides its text: the selection, and its comments' words (N3a).
struct LineMarks {
    selected: bool,
    /// The bytes of it picked as text, with nothing picked elsewhere told apart by `None`.
    picked: Option<Range<usize>>,
    comments: Option<String>,
}

/// Everything drawn over the rows of one frame, read once for all of them.
pub(super) struct OverRows {
    found: Found,
    comments: HashMap<u32, String>,
    /// In patch order.
    selected: Vec<LineAt>,
    /// Text picked freely, whose lines are the selected ones.
    pick: Option<TextPick>,
}

/// What the left button is dragging over the diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dragging {
    /// Whole lines, from their numbers.
    Lines,
    Text,
}

/// The least room a split half keeps for its text, before the pane scrolls sideways.
const SPLIT_TEXT_MIN: f32 = 160.;

/// How near the pane's top or bottom a drag starts scrolling.
const DRAG_EDGE: f32 = 8.;

/// The fewest characters a wrapped split half keeps on a line.
const WRAPPED_MIN: f32 = 8.;

/// The room a wrapped line leaves at the pane's right for the overview strip and scrollbar:
/// nothing can be scrolled out from under them.
pub(super) fn wrapped_end() -> Pixels {
    px(crate::ui::layout::OVERVIEW_END + crate::ui::layout::OVERVIEW_W + 4.)
}

/// Sizes measured once per frame for laying rows out.
#[derive(Clone, Copy)]
pub(super) struct Metrics {
    /// One character's width.
    pub ch: Pixels,
    /// A line-number column.
    pub gutter: Pixels,
    /// The `+` / `-` column.
    pub sign: Pixels,
    /// The longest line's text.
    text: Pixels,
    /// The sideways scroll, to keep a divider's words in view.
    scroll_x: Pixels,
    /// The pane's visible width.
    pub view: Pixels,
    /// Split rows (two halves) rather than unified ones.
    pub split: bool,
    /// Long lines wrap onto more lines instead of scrolling sideways.
    pub wrap: bool,
}

impl Metrics {
    /// A split half's width: half the pane, never less than room for some text.
    fn half(&self) -> Pixels {
        (self.view / 2.).max(self.gutter + self.sign + px(SPLIT_TEXT_MIN))
    }

    /// A row's full width. Every row, the hunk dividers too, is at least this wide: the list
    /// takes its sideways extent from its first row, which is a divider, so a divider only the
    /// pane's width left long lines with no sideways scroll at all.
    fn row(&self) -> Pixels {
        if self.wrap {
            Pixels::ZERO
        } else if self.split {
            self.half() * 2. + self.split_overflow()
        } else {
            self.gutter * 2. + self.sign + self.text
        }
    }

    /// How far a split half's longest line runs past its half: the shared sideways scroll.
    fn split_overflow(&self) -> Pixels {
        (self.text - (self.half() - self.gutter - self.sign)).max(Pixels::ZERO)
    }
}

impl Tab {
    /// The whitespace the open repository's diffs leave out.
    pub(super) fn diff_ws(&self) -> Whitespace {
        self.repo
            .as_ref()
            .map(|st| self.settings.repo(&st.repo.root).diff_whitespace)
            .unwrap_or_default()
    }

    /// Changes which whitespace diffs leave out, remembers it for this repository and reads the
    /// open diff again.
    pub(super) fn set_diff_ws(
        &mut self,
        f: impl Fn(&mut Whitespace) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.repo.as_ref().map(|st| st.repo.root.clone()) else {
            return;
        };
        let mut ws = self.diff_ws();
        f(&mut ws);
        self.settings.update_repo(&root, |p| p.diff_whitespace = ws);
        crate::ui::app_state::update_settings(cx, move |st| {
            st.update_repo(&root, |p| p.diff_whitespace = ws)
        });
        if let Some(src) = self.diff_open.clone() {
            self.diff_open = None;
            self.open_diff(src, cx);
        }
        cx.notify();
    }

    pub(super) fn toggle_ignore_whitespace(&mut self, cx: &mut Context<Self>) {
        let on = !self.diff_ws().all;
        self.set_diff_ws(move |w| w.all = on, cx);
    }

    /// Words, then letters, then whole lines only.
    pub(super) fn cycle_word_highlight(&mut self, cx: &mut Context<Self>) {
        self.diff_words = match self.diff_words {
            Some(Unit::Words) => Some(Unit::Letters),
            Some(Unit::Letters) => None,
            None => Some(Unit::Words),
        };
        if let Some(fp) = &self.diff_shown {
            self.diff_rows = Some(Rc::new(DiffRows::build(
                fp,
                self.diff_words,
                self.diff_colours.as_deref(),
            )));
        }
        cx.notify();
    }

    /// Highlights changed words, letters, or (`None`) whole lines only.
    pub(super) fn set_word_highlight(&mut self, unit: Option<Unit>, cx: &mut Context<Self>) {
        self.diff_words = unit;
        if let Some(fp) = &self.diff_shown {
            self.diff_rows = Some(Rc::new(DiffRows::build(
                fp,
                self.diff_words,
                self.diff_colours.as_deref(),
            )));
        }
        cx.notify();
    }

    pub(super) fn set_diff_split(&mut self, split: bool, cx: &mut Context<Self>) {
        self.diff_split = split;
        self.settings.diff_split = split;
        crate::ui::app_state::update_settings(cx, move |st| st.diff_split = split);
        cx.notify();
    }

    /// Scrolls to the next or previous hunk's divider (F7, Shift+F7).
    pub(super) fn step_hunk(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(rows) = &self.diff_rows else {
            return;
        };
        let from = self.diff_top();
        if let Some(ix) = rows.step_hunk(from, forward, self.diff_split) {
            self.show_diff_row(ix, ScrollStrategy::Top);
            cx.notify();
        }
    }

    /// Scrolls the line at `at` into the middle of the diff.
    pub(super) fn scroll_diff_to(&mut self, at: LineAt) {
        if let Some(ix) = self
            .diff_rows
            .as_ref()
            .and_then(|r| r.row_of(at, self.diff_split))
        {
            self.show_diff_row(ix, ScrollStrategy::Center);
        }
    }

    /// Every line from the selection's start to its end, in patch order.
    pub(super) fn selected_lines(&self) -> Vec<LineAt> {
        let (Some((a, b)), Some(fp)) = (self.line_selection, self.diff_shown.as_ref()) else {
            return Vec::new();
        };
        let (lo, hi) = (a.min(b), a.max(b));
        fp.hunks
            .iter()
            .enumerate()
            .flat_map(|(h, hunk)| (0..hunk.lines.len()).map(move |i| (h, i)))
            .filter(|at| *at >= lo && *at <= hi)
            .collect()
    }

    /// Copies the picked text, else the selected lines' (Ctrl+C in the diff, or its menu).
    pub(super) fn copy_diff_lines(&mut self, cx: &mut Context<Self>) {
        let Some(fp) = &self.diff_shown else {
            return;
        };
        let text = match self.text_pick.filter(|p| !p.is_empty()) {
            Some(pick) => pick.text(fp),
            None => diff_rows::copy_text(fp, &self.selected_lines()),
        };
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn select_line(&mut self, at: LineAt, extend: bool, cx: &mut Context<Self>) {
        self.line_selection = match (self.line_selection, extend) {
            (Some((anchor, _)), true) => Some((anchor, at)),
            _ => Some((at, at)),
        };
        self.text_pick = None;
        self.diff_drag = Some(Dragging::Lines);
        cx.notify();
    }

    /// A press on a line's text: the start of a pick, the word under it (twice) or the whole line
    /// (three times). With Shift the pick there is grows to it. The line is selected too, so
    /// staging, comments and the keys that act on a line still have one.
    fn press_text(
        &mut self,
        at: TextAt,
        side: Option<usize>,
        text: &str,
        e: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        let on = |byte| TextAt { byte, ..at };
        let pick = match (e.click_count, self.text_pick) {
            (_, Some(p)) if e.modifiers.shift && p.side == side => TextPick { head: at, ..p },
            (2, _) => {
                let word = word_at(text, at.byte);
                TextPick {
                    anchor: on(word.start),
                    head: on(word.end),
                    side,
                }
            }
            (n, _) if n > 2 => TextPick {
                anchor: on(0),
                head: on(text.len()),
                side,
            },
            _ => TextPick {
                anchor: at,
                head: at,
                side,
            },
        };
        self.pick_text(pick, cx);
        self.diff_drag = Some(Dragging::Text);
    }

    fn pick_text(&mut self, pick: TextPick, cx: &mut Context<Self>) {
        self.line_selection = Some((pick.anchor.line, pick.head.line));
        self.text_pick = Some(pick);
        cx.notify();
    }

    /// The pointer moved over a line with the button down: the drag's moving end follows it.
    fn drag_text(&mut self, head: TextAt, side: Option<usize>, cx: &mut Context<Self>) {
        if let Some(p) = self.text_pick.filter(|p| p.side == side && p.head != head) {
            self.pick_text(TextPick { head, ..p }, cx);
        }
    }

    /// While text or lines are dragged past the pane's top or bottom, scrolls a row that way and
    /// takes the row that comes in.
    fn drag_past(&mut self, down: bool, cx: &mut Context<Self>) {
        let (Some(rows), Some(kind)) = (self.diff_rows.clone(), self.diff_drag) else {
            return;
        };
        let count = rows.count(self.diff_split);
        let ix = if self.diff_wrap.on {
            let height = crate::ui::zoom::px(crate::ui::size::DIFF_ROW);
            self.diff_wrap
                .list
                .scroll_by(if down { height } else { -height });
            let top = self.diff_wrap.list.logical_scroll_top().item_ix;
            let bottom = self.diff_wrap.list.viewport_bounds().bottom();
            if down {
                (top..count)
                    .take_while(|ix| {
                        let b = self.diff_wrap.list.bounds_for_item(*ix);
                        b.is_some_and(|b| b.top() < bottom)
                    })
                    .last()
                    .unwrap_or(top)
            } else {
                top
            }
        } else {
            let scroll = self.diff_scroll.0.borrow();
            let Some(size) = scroll.last_item_size.filter(|_| count > 0) else {
                return;
            };
            let row = size.contents.height / count as f32;
            let handle = scroll.base_handle.clone();
            drop(scroll);
            let mut offset = handle.offset();
            offset.y = (offset.y + if down { -row } else { row })
                .clamp(-handle.max_offset().y, Pixels::ZERO);
            handle.set_offset(offset);
            let edge = if down {
                handle.bounds().size.height - row
            } else {
                Pixels::ZERO
            };
            ((edge - offset.y) / row).max(0.) as usize
        };
        let side = self.text_pick.and_then(|p| p.side);
        let cell = match self.diff_split {
            true => match rows.split.get(ix.min(count.saturating_sub(1))) {
                Some(SplitRow::Pair(l, r)) => match side {
                    Some(0) => l.as_ref(),
                    Some(_) => r.as_ref(),
                    None => r.as_ref().or(l.as_ref()),
                },
                _ => None,
            },
            false => match rows.unified.get(ix.min(count.saturating_sub(1))) {
                Some(Row::Line(c)) => Some(c),
                _ => None,
            },
        };
        if let Some(c) = cell {
            match kind {
                Dragging::Lines => self.drag_line(c.at, cx),
                Dragging::Text => {
                    let byte = if down { c.text.len() } else { 0 };
                    self.drag_text(TextAt { line: c.at, byte }, side, cx)
                }
            }
        }
        cx.notify();
    }

    /// Follows a drag outside the rows: past an edge it scrolls until the pointer comes back or the
    /// button is let go.
    fn follow_drag(&mut self, pane: Bounds<Pixels>, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.diff_drag = None;
        }
        // At the edge counts: a maximised window has nothing past its bottom to drag to.
        let edge = px(DRAG_EDGE);
        let past = match e.position.y {
            y if y < pane.top() + edge => Some(false),
            y if y > pane.bottom() - edge => Some(true),
            _ => None,
        };
        let past = past.filter(|_| self.diff_drag.is_some());
        if past == self.diff_drag_past {
            return;
        }
        self.diff_drag_past = past;
        self._diff_drag_task = past.map(|down| {
            cx.spawn(async move |this, cx| {
                loop {
                    let going = this.update(cx, |t, cx| {
                        t.drag_past(down, cx);
                        t.diff_drag.is_some()
                    });
                    if !going.unwrap_or(false) {
                        return;
                    }
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(40))
                        .await;
                }
            })
        });
    }

    fn end_diff_drag(&mut self) {
        self.diff_drag = None;
        self.diff_drag_past = None;
        self._diff_drag_task = None;
    }

    fn drag_line(&mut self, at: LineAt, cx: &mut Context<Self>) {
        if let Some((anchor, head)) = self.line_selection
            && head != at
        {
            self.line_selection = Some((anchor, at));
            cx.notify();
        }
    }

    /// The Find bar's matches, by line.
    fn found(&self) -> Found {
        let mut out: Found = HashMap::new();
        if let Some(f) = self.diff_find.as_ref() {
            for (i, (at, r)) in f.matches.iter().enumerate() {
                out.entry(*at)
                    .or_default()
                    .push((r.clone(), i == f.current));
            }
        }
        out
    }

    /// The sizes this frame's rows are laid out with; `digits` is the longest line number's
    /// length and `longest` the longest line's.
    pub(super) fn metrics(
        &self,
        digits: usize,
        longest: usize,
        window: &Window,
        cx: &App,
    ) -> Metrics {
        let font_size = window.rem_size() * 0.875;
        let font_id = window
            .text_system()
            .resolve_font(&font(cx.theme().mono_font_family.clone()));
        let ch = window
            .text_system()
            .advance(font_id, font_size, 'm')
            .map(|s| s.width)
            .unwrap_or(font_size * 0.6);
        let pad = window.rem_size();
        let wrap = self.diff_wrap.on;
        let scroll = self.diff_scroll.0.borrow();
        Metrics {
            ch,
            gutter: ch * digits as f32 + pad,
            sign: ch * 2.,
            text: ch * longest as f32 + pad,
            scroll_x: if wrap {
                Pixels::ZERO
            } else {
                -scroll.base_handle.offset().x
            },
            view: if wrap {
                self.diff_wrap.width
            } else {
                scroll.base_handle.bounds().size.width
            },
            split: self.diff_split,
            wrap,
        }
    }

    /// What is drawn over the rows this frame.
    pub(super) fn over_rows(&self) -> OverRows {
        OverRows {
            found: self.found(),
            comments: self.review_marks(),
            selected: self.selected_lines(),
            pick: self.text_pick.filter(|p| !p.is_empty()),
        }
    }

    /// Row `ix` of the open diff, unified or split.
    pub(super) fn render_diff_row(
        &self,
        ix: usize,
        rows: &DiffRows,
        m: Metrics,
        over: &OverRows,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // N3a: a pull request file's comments, beside their new-version lines.
        let mark = |c: &Cell| {
            (c.kind != LineKind::Removed)
                .then(|| over.comments.get(&(c.no as u32)).cloned())
                .flatten()
        };
        let sel = |c: &Cell| over.selected.binary_search(&c.at).is_ok();
        // Picked text shows as itself; its lines then keep only the bar at their start.
        let picked = |c: &Cell, side: Option<usize>| {
            let p = over.pick.filter(|p| p.side == side)?;
            Some(p.on_line(c.at, c.text.len(), c.kind).unwrap_or(0..0))
        };
        if !m.split {
            return match &rows.unified[ix] {
                Row::Hunk(h) => self.render_divider(ix, *h, m, cx),
                Row::Line(c) => {
                    let marks = LineMarks {
                        selected: sel(c),
                        picked: picked(c, None),
                        comments: mark(c),
                    };
                    self.render_line(ix, c, m, &over.found, marks, cx)
                }
            };
        }
        let (l, r) = match &rows.split[ix] {
            SplitRow::Hunk(h) => return self.render_divider(ix, *h, m, cx),
            SplitRow::Pair(l, r) => (l.as_ref(), r.as_ref()),
        };
        let half = |c: Option<&Cell>, side: usize, cx: &mut Context<Self>| {
            let marks = LineMarks {
                selected: c.is_some_and(sel) && over.pick.is_none_or(|p| p.side == Some(side)),
                picked: c.and_then(|c| picked(c, Some(side))),
                comments: c.filter(|_| side == 1).and_then(mark),
            };
            self.render_half(c, side, m, &over.found, marks, cx)
        };
        let left = half(l, 0, cx);
        let right = half(r, 1, cx);
        let row = div().id(("diff-row", ix));
        if m.wrap {
            return row
                .map(crate::ui::size::diff_row_wrapped)
                .w_full()
                .flex()
                .child(left)
                .child(right)
                .into_any_element();
        }
        // The halves stay pinned to the pane (`ml(scroll_x)`) and their text slides by the
        // shared sideways scroll, so scrolling one half scrolls the other. The row is as wide
        // as the pane plus that scroll's range.
        row.map(crate::ui::size::diff_row)
            .w(m.row())
            .child(
                div()
                    .ml(m.scroll_x)
                    .w(m.half() * 2.)
                    .h_full()
                    .flex()
                    .child(left)
                    .child(right),
            )
            .into_any_element()
    }

    /// The rows of the open diff, or `None` when there is nothing to draw.
    pub(super) fn render_diff_rows(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let rows = self.diff_rows.clone()?;
        if rows.unified.is_empty() {
            return None;
        }
        if let Some(eol) = rows.line_endings {
            use crate::git::patch::LineEndings;
            let text = match eol {
                LineEndings::ToLf => s::EOL_ONLY_TO_LF,
                LineEndings::ToCrlf => s::EOL_ONLY_TO_CRLF,
                LineEndings::Mixed => s::EOL_ONLY_MIXED,
            };
            return Some(crate::ui::pattern::empty(text, cx).into_any_element());
        }
        let split = self.diff_split;
        let count = if split {
            rows.split.len()
        } else {
            rows.unified.len()
        };
        let digits = rows.max_no.max(1).to_string().len();
        let longest = rows.longest;
        // The overview strips: one beside the scrollbar (the new side in split view) and, in
        // split view, one down the middle for the old side.
        let overview = {
            let found = self.found();
            let hit = |at: LineAt| {
                found
                    .get(&at)
                    .map(|v| v.iter().any(|(_, current)| *current))
            };
            if split {
                vec![
                    (diff_rows::overview(&rows, true, Some(0), hit), true),
                    (diff_rows::overview(&rows, true, Some(1), hit), false),
                ]
            } else {
                vec![(diff_rows::overview(&rows, false, None, hit), false)]
            }
        };
        let list = if self.diff_wrap.on {
            self.wrapped_rows(rows, digits, window, cx)
        } else {
            uniform_list(
                "diff-rows",
                count,
                cx.processor(move |this, range: Range<usize>, window, cx| {
                    let m = this.metrics(digits, longest, window, cx);
                    let over = this.over_rows();
                    range
                        .map(|ix| this.render_diff_row(ix, &rows, m, &over, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.diff_scroll)
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .size_full()
            .into_any_element()
        };
        // The sideways scrollbar gets a strip of its own, or it covers the last line.
        let sideways = !self.diff_wrap.on && {
            let m = self.metrics(digits, longest, window, cx);
            m.row() > m.view
        };
        let weak = cx.entity().downgrade();
        let dragged = weak.clone();
        let picked = self.text_pick.is_some_and(|p| !p.is_empty());
        let reviewing = self.forge_capabilities().inline_comments && self.reviewing_diff();
        Some(
            div()
                .id("diff-body")
                .relative()
                .size_full()
                .font_family(cx.theme().mono_font_family.clone())
                .text_sm()
                .when(sideways, |d| d.pb(px(crate::ui::layout::SCROLLBAR_STRIP)))
                .child(list)
                .child(
                    canvas(
                        |b, _, _| b,
                        move |pane, _, window, _| {
                            let up = dragged.clone();
                            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                                if phase == DispatchPhase::Capture {
                                    let _ = dragged.update(cx, |t, cx| t.follow_drag(pane, e, cx));
                                }
                            });
                            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                                if phase == DispatchPhase::Capture {
                                    let _ = up.update(cx, |t, _| t.end_diff_drag());
                                }
                            });
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .children(
                    overview
                        .into_iter()
                        .map(|(marks, middle)| self.render_overview(marks, count, middle, cx)),
                )
                .map(|d| {
                    if self.diff_wrap.on {
                        d.vertical_scrollbar(&self.diff_wrap.list)
                    } else {
                        d.scrollbar(&self.diff_scroll, ScrollbarAxis::Horizontal)
                            .child(crate::ui::layout::above_strip(sideways, &self.diff_scroll))
                    }
                })
                .context_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                    let (weak, w2, w3) = (weak.clone(), weak.clone(), weak.clone());
                    let (w4, w5) = (w3.clone(), w3.clone());
                    let copy_label = if picked { s::COPY_TEXT } else { s::COPY_LINES };
                    menu.item(
                        crate::ui::menus::item(copy_label).on_click(move |_, _, cx| {
                            let _ = weak.update(cx, |this, cx| this.copy_diff_lines(cx));
                        }),
                    )
                    // N2c: the selection staged from the menu too, in both layouts.
                    .item(
                        crate::ui::menus::item(s::CMD_STAGE_LINES).on_click(move |_, w, cx| {
                            let _ = w2.update(cx, |this, cx| this.stage_selection(w, cx));
                        }),
                    )
                    // N2d: the selected line's story.
                    .item(
                        crate::ui::menus::item(s::CMD_WHAT_HAPPENED).on_click(move |_, w, cx| {
                            let _ = w3.update(cx, |this, cx| this.what_happened_in_diff(w, cx));
                        }),
                    )
                    // N3a: comments and suggested changes on a pull request's lines.
                    .when(reviewing, |m| {
                        m.item(crate::ui::menus::item(s::CMD_COMMENT_ON_LINE).on_click(
                            move |_, w, cx| {
                                let _ =
                                    w4.update(cx, |this, cx| this.comment_on_lines(false, w, cx));
                            },
                        ))
                        .item(
                            crate::ui::menus::item(s::CMD_SUGGEST_CHANGE).on_click(
                                move |_, w, cx| {
                                    let _ = w5
                                        .update(cx, |this, cx| this.comment_on_lines(true, w, cx));
                                },
                            ),
                        )
                    })
                }))
                .into_any_element(),
        )
    }

    fn shows(&self, m: Metrics) -> crate::ui::unusual::Show {
        crate::ui::unusual::Show {
            boxes: self.settings.show_unusual_chars,
            wrap: m.wrap,
            select: false,
        }
    }

    /// The tints for a line of `kind`: the row's, and its changed words'.
    fn tints(kind: LineKind, theme: &gpui_kit::component::Theme) -> Option<(Hsla, Hsla)> {
        match kind {
            LineKind::Added => Some((theme.success.opacity(0.14), theme.success.opacity(0.4))),
            LineKind::Removed => Some((theme.danger.opacity(0.14), theme.danger.opacity(0.4))),
            LineKind::Context => None,
        }
    }

    /// A line's text with its changed words and Find matches painted.
    fn line_text(
        c: &Cell,
        found: &Found,
        picked: Option<Range<usize>>,
        drawn: &mut Pieces,
        theme: &gpui_kit::component::Theme,
        show: crate::ui::unusual::Show,
        cx: &App,
    ) -> AnyElement {
        let word = Self::tints(c.kind, theme).map(|t| t.1);
        let none = Vec::new();
        let runs = diff_rows::paint_runs(c.text.len(), &c.words, found.get(&c.at).unwrap_or(&none));
        let highlights: Vec<(Range<usize>, HighlightStyle)> = runs
            .into_iter()
            .filter_map(|(r, p)| {
                let bg = match p {
                    Paint::Word => word?,
                    Paint::Found => theme.warning.opacity(0.3),
                    Paint::Current => theme.warning.opacity(0.65),
                };
                Some((
                    r,
                    HighlightStyle {
                        background_color: Some(bg),
                        ..Default::default()
                    },
                ))
            })
            .collect();
        // Syntax colours sit under the changed-word and Find backgrounds (decisions/syntax-colours.md).
        let syntax = &theme.highlight_theme.style.syntax;
        let colours: Vec<(Range<usize>, HighlightStyle)> = c
            .syntax
            .iter()
            .filter(|(r, _)| r.end <= c.text.len())
            .filter_map(|(r, name)| Some((r.clone(), syntax.style(name)?)))
            .collect();
        let highlights: Vec<(Range<usize>, HighlightStyle)> =
            combine_highlights(colours, highlights).collect();
        // Over them all: what is picked.
        let picked = picked.filter(|r| !r.is_empty()).map(|r| {
            let background_color = Some(theme.selection);
            (
                r,
                HighlightStyle {
                    background_color,
                    ..Default::default()
                },
            )
        });
        let highlights: Vec<_> = combine_highlights(highlights, picked).collect();
        crate::ui::unusual::line_in(
            format!("diff-u-{}-{}", c.at.0, c.at.1),
            c.text.clone().into(),
            highlights,
            show,
            drawn,
            cx,
        )
    }

    fn gutter(no: Option<usize>, m: Metrics, theme: &gpui_kit::component::Theme) -> Div {
        div()
            .flex_none()
            .w(m.gutter)
            .when(!m.wrap, |d| d.h_full().items_center())
            .flex()
            .justify_end()
            .px_2()
            .text_color(theme.muted_foreground)
            .children(no.map(|n| n.to_string()))
    }

    fn sign(kind: LineKind, m: Metrics, theme: &gpui_kit::component::Theme) -> Div {
        let (mark, color) = match kind {
            LineKind::Added => ("+", theme.success),
            LineKind::Removed => ("-", theme.danger),
            LineKind::Context => ("", theme.muted_foreground),
        };
        div()
            .flex_none()
            .w(m.sign)
            .flex()
            .justify_center()
            .text_color(color)
            .child(mark)
    }

    /// A selected line's overlay, over its tint.
    /// A line with comments on it (N3a): a bar at the row's start and the comments in a tooltip
    /// over the new line number.
    fn comment_mark(
        gutter: Div,
        id: ElementId,
        words: Option<String>,
        theme: &gpui_kit::component::Theme,
    ) -> AnyElement {
        match words {
            None => gutter.into_any_element(),
            Some(w) => gutter
                .id(id)
                .relative()
                .border_l_2()
                .border_color(theme.warning)
                .bg(theme.warning.opacity(0.18))
                .tooltip(crate::ui::menus::tip(format!("{}\n{w}", s::LINE_COMMENTS)))
                .into_any_element(),
        }
    }

    /// `whole` tints the row; with text picked only the bar at its start shows.
    fn selection_mark(whole: bool, theme: &gpui_kit::component::Theme) -> Div {
        div()
            .absolute()
            .inset_0()
            .when(whole, |d| d.bg(theme.primary.opacity(0.18)))
            .border_l_2()
            .border_color(theme.primary)
    }

    /// A line's presses and drags: on its text they pick text, on its numbers whole lines.
    /// `drawn` is where its text is, and `side` its split half.
    fn line_events<E: InteractiveElement>(
        el: E,
        c: &Cell,
        side: Option<usize>,
        drawn: Pieces,
        cx: &mut Context<Self>,
    ) -> E {
        let (line, text) = (c.at, SharedString::from(c.text.clone()));
        let (moved, len) = (drawn.clone(), text.len());
        el.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                if drawn.left().is_some_and(|left| e.position.x >= left) {
                    let byte = drawn.byte_at(e.position, text.len());
                    this.press_text(TextAt { line, byte }, side, &text, e, cx)
                } else {
                    this.select_line(line, e.modifiers.shift, cx)
                }
            }),
        )
        .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
            if e.pressed_button != Some(MouseButton::Left) {
                return;
            }
            match this.diff_drag {
                Some(Dragging::Lines) => this.drag_line(line, cx),
                Some(Dragging::Text) => {
                    let byte = moved.byte_at(e.position, len);
                    this.drag_text(TextAt { line, byte }, side, cx)
                }
                None => {}
            }
        }))
    }

    /// A unified row: old and new numbers, the sign, the text; the tint fills the whole row.
    fn render_line(
        &self,
        ix: usize,
        c: &Cell,
        m: Metrics,
        found: &Found,
        marks: LineMarks,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let LineMarks {
            selected,
            picked,
            comments: mark,
        } = marks;
        let theme = cx.theme().clone();
        let whole = picked.is_none();
        let mut drawn = Pieces::default();
        let text = Self::line_text(c, found, picked, &mut drawn, &theme, self.shows(m), cx);
        let (old, new) = match c.kind {
            LineKind::Removed => (Some(c.no), None),
            LineKind::Added => (None, Some(c.no)),
            LineKind::Context => (c.old_no, Some(c.no)),
        };
        let row = div()
            .id(("diff-row", ix))
            .relative()
            .map(|d| {
                if m.wrap {
                    crate::ui::size::diff_row_wrapped(d)
                } else {
                    crate::ui::size::diff_row(d).items_center()
                }
            })
            .w_full()
            .min_w(m.row())
            .flex()
            .when_some(Self::tints(c.kind, &theme), |d, t| d.bg(t.0))
            .when(selected, |d| d.child(Self::selection_mark(whole, &theme)))
            .child(Self::gutter(old, m, &theme))
            .child(Self::comment_mark(
                Self::gutter(new, m, &theme),
                ("diff-mark", ix).into(),
                mark,
                &theme,
            ))
            .child(Self::sign(c.kind, m, &theme))
            .child(
                div()
                    .map(|d| {
                        if m.wrap {
                            d.flex_1().min_w_0().pr(wrapped_end())
                        } else {
                            d.flex_none().whitespace_nowrap().pr_2()
                        }
                    })
                    .cursor_text()
                    .debug_selector(|| format!("diff-text-{}-{}", c.at.0, c.at.1))
                    .child(text),
            );
        Self::line_events(row, c, None, drawn, cx).into_any_element()
    }

    /// An overview strip: every changed line and Find match as a tick at its place in the
    /// file, so a long diff shows where its changes are; a press jumps there. `middle` puts it
    /// down the split view's centre line (the old side's), else beside the scrollbar.
    fn render_overview(
        &self,
        marks: Vec<(usize, diff_rows::Mark)>,
        count: usize,
        middle: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let bounds: Rc<std::cell::Cell<Bounds<Pixels>>> = Rc::default();
        let at = bounds.clone();
        let width = px(crate::ui::layout::OVERVIEW_W);
        // Wrapped, a row's place is the lines drawn above it, not its number.
        let wrapped = self.diff_wrap.on.then(|| self.diff_wrap.lines.clone());
        let placed = wrapped.clone();
        div()
            .id(if middle {
                "diff-overview-old"
            } else {
                "diff-overview"
            })
            .absolute()
            .top_0()
            .bottom(px(crate::ui::layout::OVERVIEW_END))
            .w(width)
            .map(|d| {
                if middle {
                    d.left(relative(0.5)).ml(-width / 2.)
                } else {
                    d.right(px(crate::ui::layout::OVERVIEW_END))
                }
            })
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    let b = at.get();
                    if b.size.height <= Pixels::ZERO || count == 0 {
                        return;
                    }
                    let f = ((e.position.y - b.origin.y) / b.size.height).clamp(0., 1.);
                    let ix = ((f * count as f32) as usize).min(count - 1);
                    let ix = wrapped.as_ref().map_or(ix, |w| w.row_at(f));
                    this.show_diff_row(ix, ScrollStrategy::Center);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    move |b, _, _| bounds.set(b),
                    move |b, _, window, _| {
                        if count == 0 {
                            return;
                        }
                        let lines = placed.as_ref().map_or(count, |w| w.total());
                        let step = b.size.height / lines.max(1) as f32;
                        // A diff that fits on screen needs no map: every change is in view.
                        if step >= gpui::px(crate::ui::layout::OVERVIEW_FITS) {
                            return;
                        }
                        let tall = step.max(gpui::px(3.));
                        for (row, m) in &marks {
                            let color = match m {
                                diff_rows::Mark::Added => theme.success,
                                diff_rows::Mark::Removed => theme.danger,
                                diff_rows::Mark::Found(true) => theme.warning,
                                diff_rows::Mark::Found(false) => theme.warning.opacity(0.7),
                            };
                            let line = placed.as_ref().map_or(*row, |w| w.above(*row));
                            let origin = point(b.origin.x, b.origin.y + step * line as f32);
                            let size = size(b.size.width, tall);
                            window.paint_quad(fill(Bounds { origin, size }, color));
                        }
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }

    /// One side of a split row; an empty side is shaded so the gap reads as "nothing here".
    fn render_half(
        &self,
        c: Option<&Cell>,
        side: usize,
        m: Metrics,
        found: &Found,
        marks: LineMarks,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let LineMarks {
            selected,
            picked,
            comments: mark,
        } = marks;
        let theme = cx.theme().clone();
        let base = div()
            .relative()
            .map(|d| {
                if m.wrap {
                    d.flex_1().min_w(m.gutter + m.sign + m.ch * WRAPPED_MIN)
                } else {
                    d.flex_none().w(m.half()).h_full().items_center()
                }
            })
            .overflow_hidden()
            .flex()
            .when(side == 1, |d| d.border_l_2().border_color(theme.border));
        let Some(c) = c else {
            return base.bg(theme.muted.opacity(0.5)).into_any_element();
        };
        let whole = picked.is_none();
        let mut drawn = Pieces::default();
        let text = Self::line_text(c, found, picked, &mut drawn, &theme, self.shows(m), cx);
        let half = base
            .id(("diff-half", side * 1_000_000 + c.at.0 * 100_000 + c.at.1))
            .when_some(Self::tints(c.kind, &theme), |d, t| d.bg(t.0))
            .when(selected, |d| d.child(Self::selection_mark(whole, &theme)))
            .child(Self::comment_mark(
                Self::gutter(Some(c.no), m, &theme),
                (
                    "diff-half-mark",
                    side * 1_000_000 + c.at.0 * 100_000 + c.at.1,
                )
                    .into(),
                mark,
                &theme,
            ))
            .child(Self::sign(c.kind, m, &theme))
            .child(
                // The text alone slides with the shared sideways scroll; the line number and
                // sign stay put. Its own clip keeps the slid text off the gutter.
                if m.wrap {
                    let text = div().flex_1().min_w_0().cursor_text().child(text);
                    if side == 1 {
                        text.pr(wrapped_end())
                    } else {
                        text.pr_2()
                    }
                } else {
                    div()
                        .flex_1()
                        .h_full()
                        .overflow_hidden()
                        .cursor_text()
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .flex_none()
                                .ml(-m.scroll_x)
                                .debug_selector(|| format!("diff-half-{side}-{}", c.at.1))
                                .whitespace_nowrap()
                                .pr_2()
                                .child(text),
                        )
                },
            );
        Self::line_events(half, c, Some(side), drawn, cx).into_any_element()
    }

    /// The divider before hunk `h`: "Lines 10–24 · fn name" and its Stage / Unstage / Discard
    /// buttons, in a band of the theme's border colour across the pane.
    fn render_divider(
        &self,
        ix: usize,
        h: usize,
        m: Metrics,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let label = self
            .diff_shown
            .as_ref()
            .and_then(|fp| fp.hunks.get(h))
            .map(|hk| staging::hunk_label(hk.new_start, hk.new_count, &hk.section))
            .unwrap_or_default();
        let buttons = self.hunk_buttons(h, cx);
        div()
            .id(("diff-row", ix))
            .map(crate::ui::size::diff_row)
            .w_full()
            .min_w(m.row())
            .flex()
            .items_center()
            .bg(theme.border.opacity(0.45))
            .border_y_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .ml(m.scroll_x)
                    .px_2()
                    .font_family(theme.font_family.clone())
                    .text_xs()
                    .text_color(theme.foreground)
                    .child(div().whitespace_nowrap().child(label))
                    .children(buttons),
            )
            .into_any_element()
    }
}
