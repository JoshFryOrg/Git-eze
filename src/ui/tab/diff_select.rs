//! Selecting in the diff: whole lines from the gutter, or text from any character to any other,
//! and the drags that do it, scrolling on past the pane's edges (`app::text_pick` holds the pure
//! part, `diff_view` draws it).

use super::diff_view::{DRAG_EDGE, Dragging, LineAt};
use super::*;
use crate::app::diff_rows::{self, Row, SplitRow};
use crate::app::text_pick::{TextAt, TextPick, word_at};
use crate::ui::zoom::px;

impl Tab {
    /// Every line from the selection's start to its end, in patch order.
    pub(super) fn selected_lines(&self) -> Vec<LineAt> {
        let (Some((a, b)), Some(fp)) = (self.line_selection, self.diff_shown.as_ref()) else {
            return Vec::new();
        };
        let (lo, hi) = (a.min(b), a.max(b));
        // Text picked in one split half leaves the other half's changes out of staging too.
        let takes = |kind| self.text_pick.is_none_or(|p| p.takes(kind));
        fp.hunks
            .iter()
            .enumerate()
            .flat_map(|(h, hunk)| {
                let lines = hunk.lines.iter().enumerate();
                lines.map(move |(i, l)| ((h, i), l.kind))
            })
            .filter(|(at, kind)| *at >= lo && *at <= hi && takes(*kind))
            .map(|(at, _)| at)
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

    pub(super) fn select_line(&mut self, at: LineAt, extend: bool, cx: &mut Context<Self>) {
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
    pub(super) fn press_text(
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

    /// Lets go of picked text and its lines, which the other layout could not show: copying and
    /// staging would act on them unseen. A line that was only clicked stays selected.
    pub(super) fn drop_text_pick(&mut self) {
        if self.text_pick.take().is_some_and(|p| !p.is_empty()) {
            self.line_selection = None;
        }
        self.end_diff_drag();
    }

    /// The pointer moved over a line with the button down: the drag's moving end follows it.
    pub(super) fn drag_text(&mut self, head: TextAt, side: Option<usize>, cx: &mut Context<Self>) {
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
    pub(super) fn follow_drag(
        &mut self,
        pane: Bounds<Pixels>,
        e: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn end_diff_drag(&mut self) {
        self.diff_drag = None;
        self.diff_drag_past = None;
        self._diff_drag_task = None;
    }

    pub(super) fn drag_line(&mut self, at: LineAt, cx: &mut Context<Self>) {
        if let Some((anchor, head)) = self.line_selection
            && head != at
        {
            self.line_selection = Some((anchor, at));
            cx.notify();
        }
    }
}
