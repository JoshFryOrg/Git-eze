//! Makes a line drawn in pieces (text and boxed characters) one run of selectable text, as
//! `SelectableText` does for plain text. A box counts as the character it stands for, so what is
//! copied is the line's own text, never a box's label.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::base::{TextSelectionHandle, TextSelectionRegistration, TextSelectionRun};
use gpui_kit::*;

/// A laid-out piece: the bytes of the line it stands for, its layout, and whether it is a box.
pub(super) struct Piece {
    pub range: Range<usize>,
    pub text: SharedString,
    pub layout: TextLayout,
    pub boxed: bool,
}

pub(super) struct SelectableLine {
    pub id: SharedString,
    pub text: SharedString,
    pub pieces: Vec<Piece>,
    pub row: AnyElement,
}

/// Kept between frames: the line's place in the window's selection and what it would copy.
struct Kept {
    handle: TextSelectionHandle,
    copied: Rc<RefCell<String>>,
    _refresh: Subscription,
}

/// The bytes of the line picked, from what is picked of each piece: from the first to the last,
/// a box being all or nothing.
fn picked(
    pieces: &[(Range<usize>, bool)],
    ranges: &[Option<Range<usize>>],
) -> Option<Range<usize>> {
    let mut out: Option<Range<usize>> = None;
    for ((whole, boxed), range) in pieces.iter().zip(ranges) {
        let Some(r) = range else { continue };
        let r = match boxed {
            true => whole.clone(),
            false => whole.start + r.start..whole.start + r.end,
        };
        out = Some(match out {
            Some(o) => o.start.min(r.start)..o.end.max(r.end),
            None => r,
        });
    }
    out
}

/// The areas behind bytes `range` of `layout`, one a visual line.
fn areas(layout: &TextLayout, range: Range<usize>) -> Vec<Bounds<Pixels>> {
    let (Some(from), Some(to)) = (
        layout.position_for_index(range.start),
        layout.position_for_index(range.end),
    ) else {
        return Vec::new();
    };
    let (b, height) = (layout.bounds(), layout.line_height());
    let mut out = Vec::new();
    let mut y = from.y;
    while y <= to.y {
        let left = if y == from.y { from.x } else { b.left() };
        let right = if y + height > to.y { to.x } else { b.right() };
        out.push(Bounds::from_corners(
            point(left, y),
            point(right, y + height),
        ));
        y += height;
    }
    out
}

impl Element for SelectableLine {
    type RequestLayoutState = (TextSelectionHandle, Rc<RefCell<String>>);
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::Name(self.id.clone()))
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let layout = self.row.request_layout(window, cx);
        let Some(id) = id else {
            let handle = TextSelectionHandle::new(self.text.clone(), cx);
            return (layout, (handle, Rc::default()));
        };
        let kept = window.with_element_state(id, |kept: Option<Kept>, window| {
            let kept = kept.unwrap_or_else(|| {
                let handle = TextSelectionHandle::new(self.text.clone(), cx);
                let copied: Rc<RefCell<String>> = Rc::default();
                let copy = copied.clone();
                handle.copy_with(move |_| copy.borrow().clone(), cx);
                let _refresh = handle.refresh_window_on_change(window, cx);
                Kept {
                    handle,
                    copied,
                    _refresh,
                }
            });
            ((kept.handle.clone(), kept.copied.clone()), kept)
        });
        (layout, kept)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.row.prepaint(window, cx);
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (handle, copied): &mut Self::RequestLayoutState,
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let place = TextSelectionRegistration::new(hitbox.clone(), bounds)
            .with_text_bounds(self.pieces.iter().map(|p| p.layout.bounds()).collect())
            .with_rendered_element(handle, window, cx)
            .in_paint_order();
        handle.register(place, window, cx);
        let runs: Vec<TextSelectionRun> = (self.pieces.iter().zip(0..))
            .map(|(p, i)| {
                TextSelectionRun::new(p.text.clone(), p.layout.clone(), p.layout.bounds())
                    .with_document_order(i)
            })
            .collect();
        let projection = handle.update_runs(&runs, cx);
        let wholes: Vec<_> = (self.pieces.iter().map(|p| (p.range.clone(), p.boxed))).collect();
        let text = picked(&wholes, projection.ranges())
            .map_or_else(String::new, |r| self.text[r].to_string());
        if *copied.borrow() != text {
            *copied.borrow_mut() = text;
            window.refresh();
        }
        let color = gpui_kit::base::Theme::global(cx).tokens.colors.selection;
        for (p, range) in self.pieces.iter().zip(projection.ranges()) {
            let Some(range) = range.clone() else { continue };
            let range = if p.boxed { 0..p.text.len() } else { range };
            for area in areas(&p.layout, range) {
                window.paint_quad(fill(area, color));
            }
        }
        self.row.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::picked;

    #[test]
    fn a_box_is_taken_whole_and_kept_between_pieces() {
        // "ab<box, 3 bytes>cd"
        let pieces = [(0..2, false), (2..5, true), (5..7, false)];
        let all = [Some(1..2), Some(1..2), Some(0..1)];
        assert_eq!(picked(&pieces, &all), Some(1..6));
        assert_eq!(picked(&pieces, &[None, Some(3..4), None]), Some(2..5));
        assert_eq!(picked(&pieces, &[Some(0..1), None, None]), Some(0..1));
        assert_eq!(picked(&pieces, &[None, None, None]), None);
    }
}
