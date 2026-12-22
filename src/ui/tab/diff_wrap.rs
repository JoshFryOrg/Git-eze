//! "Wrap lines" in the diff. Off, the diff is the one list of same-height rows in `diff_view`,
//! untouched. On, the same rows are drawn by GPUI's `list`, which takes rows of any height and
//! measures only those near the screen; the rest are placed by a guess from their characters
//! ([`WrappedLines`]), so a long file opens as fast and the scrollbar is right from the start.

use std::rc::Rc;

use super::diff_view::OverRows;
use super::*;
use crate::app::diff_rows::{DiffRows, WrappedLines};
use crate::ui::size::DIFF_ROW;
use crate::ui::zoom::px;

/// What the list's rows were last placed for: any change places them again.
#[derive(Clone)]
struct Placed {
    rows: Rc<DiffRows>,
    split: bool,
    columns: usize,
    row_height: Pixels,
}

pub(super) struct Wrap {
    pub on: bool,
    pub list: ListState,
    /// The pane's width, read as it is drawn.
    pub width: Pixels,
    /// Where each row starts, for the rows not measured yet and the overview strip.
    pub lines: Rc<WrappedLines>,
    placed: Option<Placed>,
    /// A row to scroll to once the rows are placed.
    goto: Option<(usize, ScrollStrategy)>,
}

impl Wrap {
    pub fn new(on: bool) -> Self {
        Self {
            on,
            list: ListState::new(0, ListAlignment::Top, px(200.)),
            width: Pixels::ZERO,
            lines: Rc::default(),
            placed: None,
            goto: None,
        }
    }

    /// Another file: from its top.
    pub fn new_file(&mut self) {
        *self = Self {
            width: self.width,
            ..Self::new(self.on)
        };
    }

    /// Gives the list `now`'s rows when they, the columns or the zoom changed, keeping the row at
    /// the top, then makes the scroll that was asked for.
    fn place(&mut self, now: Placed) {
        let same = self.placed.as_ref().is_some_and(|p| {
            Rc::ptr_eq(&p.rows, &now.rows)
                && (p.split, p.columns, p.row_height) == (now.split, now.columns, now.row_height)
        });
        if !same {
            self.lines = Rc::new(now.rows.wrapped(now.split, now.columns));
            let count = now.rows.count(now.split);
            let usual = now.row_height * (self.lines.total() as f32 / count.max(1) as f32);
            let top = self.list.logical_scroll_top();
            self.list.reset_with_uniform_height(count, usual);
            self.list.scroll_to(top);
            self.placed = Some(now.clone());
        }
        let height = self.list.viewport_bounds().size.height;
        if self.width <= Pixels::ZERO || height <= Pixels::ZERO {
            return;
        }
        let Some((ix, at)) = self.goto.take() else {
            return;
        };
        // `list` scrolls a row to the top; centred is the row half a pane of lines above it.
        let above = match at {
            ScrollStrategy::Center => ((height / now.row_height - 1.) / 2.).max(0.) as usize,
            _ => 0,
        };
        let line = self.lines.above(ix).saturating_sub(above);
        let item_ix = self.lines.row_of(line);
        let into = line - self.lines.above(item_ix);
        self.list.scroll_to(ListOffset {
            item_ix,
            offset_in_item: now.row_height * into as f32,
        });
    }
}

impl Tab {
    /// The first row on screen, or the one about to be.
    pub(super) fn diff_top(&self) -> usize {
        if self.diff_wrap.on {
            let asked = self.diff_wrap.goto.as_ref().map(|(ix, _)| *ix);
            asked.unwrap_or_else(|| self.diff_wrap.list.logical_scroll_top().item_ix)
        } else {
            // The list never tells its handle where each row is, so the row comes from how far
            // it is scrolled.
            let scroll = self.diff_scroll.0.borrow();
            if let Some(asked) = &scroll.deferred_scroll_to_item {
                return asked.item_index;
            }
            let count = self
                .diff_rows
                .as_ref()
                .map_or(0, |r| r.count(self.diff_split));
            let Some(size) = scroll.last_item_size.filter(|_| count > 0) else {
                return 0;
            };
            let row = size.contents.height / count as f32;
            // A row scrolled to exactly may read a hair short of it.
            ((-scroll.base_handle.offset().y / row + 0.01).max(0.)) as usize
        }
    }

    /// Scrolls the diff to row `ix`, at its top or in its middle.
    pub(super) fn show_diff_row(&mut self, ix: usize, at: ScrollStrategy) {
        if self.diff_wrap.on {
            self.diff_wrap.goto = Some((ix, at));
        } else if matches!(at, ScrollStrategy::Top) {
            self.diff_scroll.scroll_to_item_strict(ix, at);
        } else {
            self.diff_scroll.scroll_to_item(ix, at);
        }
    }

    /// Wraps long lines, or not, keeps the line at the top and remembers the choice.
    pub(super) fn toggle_wrap(&mut self, cx: &mut Context<Self>) {
        let top = self.diff_top();
        let on = !self.diff_wrap.on;
        self.diff_wrap.on = on;
        self.show_diff_row(top, ScrollStrategy::Top);
        self.settings.diff_wrap = on;
        app_state::update_settings(cx, move |st| st.diff_wrap = on);
        cx.notify();
    }

    /// The diff's rows, wrapped.
    pub(super) fn wrapped_rows(
        &mut self,
        rows: Rc<DiffRows>,
        digits: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let m = self.metrics(digits, 0, window, cx);
        let pad = super::diff_view::wrapped_end();
        let text = if m.split {
            m.view / 2. - m.gutter - m.sign - pad
        } else {
            m.view - m.gutter * 2. - m.sign - pad
        };
        self.diff_wrap.place(Placed {
            rows: rows.clone(),
            split: m.split,
            columns: ((text / m.ch) as usize).max(1),
            row_height: window.rem_size() * DIFF_ROW,
        });
        let over: OverRows = self.over_rows();
        let known = self.diff_wrap.width;
        let weak = cx.entity().downgrade();
        div()
            .size_full()
            .child(
                // The pane's width, told to the tab when it changed: the columns follow it.
                canvas(
                    move |b, _, cx| {
                        if b.size.width == known {
                            return;
                        }
                        cx.defer(move |cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.diff_wrap.width = b.size.width;
                                cx.notify();
                            });
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                list(
                    self.diff_wrap.list.clone(),
                    cx.processor(move |this, ix, _, cx| {
                        this.render_diff_row(ix, &rows, m, &over, cx)
                    }),
                )
                .size_full(),
            )
            .into_any_element()
    }
}
