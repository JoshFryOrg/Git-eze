//! Draws a line of text with its invisible and unusual characters (N2k, `app::unusual`) as small
//! boxes outlined in the theme's warning colour, each holding a short label ("ZWSP", "U+202E")
//! and naming the character and its code point in a tooltip. The one way every view (diff, blame,
//! file view) shows them; the text itself is never changed, so copying and staging still use
//! the real characters.

use std::cmp::Ordering;
use std::ops::Range;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::unusual;
use crate::ui::size::Radius as _;
use crate::ui::strings as s;

mod selectable;
use selectable::{Piece, SelectableLine};

/// The longest wrapped line drawn a word at a time, in bytes.
const WORDS_UP_TO: usize = 2000;

/// How a line is drawn.
#[derive(Clone, Copy)]
pub struct Show {
    /// Unusual characters as boxes.
    pub boxes: bool,
    /// The line wraps: its pieces go onto more lines too.
    pub wrap: bool,
    /// The text can be selected and copied by itself, for a line no view selects for.
    pub select: bool,
}

impl From<bool> for Show {
    fn from(boxes: bool) -> Self {
        Self {
            boxes,
            wrap: false,
            select: false,
        }
    }
}

/// `text` with `highlights` (byte ranges into `text`), its unusual characters boxed when `show`
/// is on. With nothing to box it is a plain `StyledText`, as before.
pub fn line(
    id: impl Into<SharedString>,
    text: SharedString,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    show: impl Into<Show>,
    cx: &App,
) -> AnyElement {
    line_in(id, text, highlights, show, &mut Pieces::default(), cx)
}

/// A drawn line's stretches of text and its boxes, in order, to tell which character is under the
/// pointer.
#[derive(Clone, Default)]
pub struct Pieces(Vec<Drawn>);

#[derive(Clone)]
struct Drawn {
    /// The bytes of the line it stands for.
    range: Range<usize>,
    layout: TextLayout,
    /// A box, whose label is not the line's text: before it or after it, never inside.
    boxed: bool,
}

impl Pieces {
    /// The line's left edge.
    pub fn left(&self) -> Option<Pixels> {
        self.0.first().map(|d| d.layout.bounds().left())
    }

    /// The gap between characters nearest `at`, as a byte of the line, `len` bytes long.
    pub fn byte_at(&self, at: Point<Pixels>, len: usize) -> usize {
        let away = |l: &TextLayout| {
            let b = l.bounds();
            let out = |v: Pixels, lo: Pixels, hi: Pixels| f32::from((lo - v).max(v - hi)).max(0.);
            let (x, y) = (
                out(at.x, b.left(), b.right()),
                out(at.y, b.top(), b.bottom()),
            );
            (y, x)
        };
        let nearest = self.0.iter().min_by(|a, b| {
            let (a, b) = (away(&a.layout), away(&b.layout));
            a.partial_cmp(&b).unwrap_or(Ordering::Equal)
        });
        let Some(Drawn {
            range,
            layout,
            boxed,
        }) = nearest
        else {
            return 0;
        };
        let b = layout.bounds();
        if *boxed {
            let after = at.x > b.center().x;
            return if after { range.end } else { range.start }.min(len);
        }
        // A row is taller than its text: a press just above or below is on the line all the same.
        let y = at.y.min(b.bottom() - Pixels::from(1.0_f32)).max(b.top());
        let byte = match layout.index_for_position(point(at.x, y)) {
            Err(i) => i,
            Ok(i) => {
                // Past the middle of a character is after it.
                let text = layout.text();
                let next = i + text[i..].chars().next().map_or(0, char::len_utf8);
                match (
                    layout.position_for_index(i),
                    layout.position_for_index(next),
                ) {
                    (Some(a), Some(b)) if a.y == b.y && at.x > (a.x + b.x) / 2. => next,
                    _ => i,
                }
            }
        };
        (range.start + byte).min(len)
    }
}

/// [`line`], noting where its text is in `pieces`.
pub fn line_in(
    id: impl Into<SharedString>,
    text: SharedString,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    show: impl Into<Show>,
    drawn: &mut Pieces,
    cx: &App,
) -> AnyElement {
    let show = show.into();
    let found = if show.boxes {
        unusual::find(&text)
    } else {
        Vec::new()
    };
    if found.is_empty() {
        if show.select {
            return gpui_kit::base::SelectableText::new(id.into(), text)
                .in_paint_order()
                .highlights(highlights)
                .into_any_element();
        }
        let range = 0..text.len();
        let text = StyledText::new(text).with_highlights(highlights);
        drawn.0.push(Drawn {
            range,
            layout: text.layout().clone(),
            boxed: false,
        });
        return text.into_any_element();
    }
    let id: SharedString = id.into();
    let theme = cx.theme();
    let mut row = div().flex().items_center().map(|d| {
        if show.wrap {
            d.flex_wrap()
        } else {
            d.flex_none()
        }
    });
    let mut pieces = unusual::pieces(text.len(), &found);
    // Wrapped, each word is a piece of its own, so the line breaks between words around a box
    // too. A very long line keeps whole pieces, which break inside themselves.
    if show.wrap && text.len() <= WORDS_UP_TO {
        pieces = unusual::words(&text, pieces);
    }
    let mut selectable: Vec<Piece> = Vec::new();
    for (range, which) in pieces {
        let inside: Vec<(Range<usize>, HighlightStyle)> = highlights
            .iter()
            .filter(|(r, _)| r.start < range.end && r.end > range.start)
            .map(|(r, h)| {
                (
                    r.start.max(range.start) - range.start..r.end.min(range.end) - range.start,
                    *h,
                )
            })
            .collect();
        match which {
            None => {
                let words = SharedString::from(text[range.clone()].to_string());
                let text = StyledText::new(words.clone()).with_highlights(inside);
                drawn.0.push(Drawn {
                    range: range.clone(),
                    layout: text.layout().clone(),
                    boxed: false,
                });
                selectable.push(Piece {
                    range,
                    text: words,
                    layout: text.layout().clone(),
                    boxed: false,
                });
                row = if show.wrap {
                    // Never wider than the line: a word longer than it breaks.
                    row.child(div().min_w_0().max_w_full().child(text))
                } else {
                    row.child(text)
                };
            }
            Some(i) => {
                let f = &found[i];
                let label = SharedString::from(s::unusual_label(f.kind, f.ch));
                let words = StyledText::new(label.clone());
                drawn.0.push(Drawn {
                    range: range.clone(),
                    layout: words.layout().clone(),
                    boxed: true,
                });
                selectable.push(Piece {
                    range,
                    text: label,
                    layout: words.layout().clone(),
                    boxed: true,
                });
                let bg = inside.iter().find_map(|(_, h)| h.background_color);
                row = row.child(
                    div()
                        .id(ElementId::NamedInteger(id.clone(), i as u64))
                        .flex_none()
                        .flex()
                        .items_center()
                        .px_1()
                        .border_1()
                        .border_color(theme.warning)
                        .radius_row()
                        .text_color(theme.warning)
                        .text_size(rems(0.65))
                        .line_height(rems(0.9))
                        .when_some(bg, |d, bg| d.bg(bg))
                        .child(words)
                        .tooltip(crate::ui::menus::tip(s::unusual_name(f.kind, f.ch))),
                );
            }
        }
    }
    if show.select {
        let name = id.clone();
        return SelectableLine {
            id,
            text,
            pieces: selectable,
            row: row
                .debug_selector(move || name.to_string())
                .into_any_element(),
        }
        .into_any_element();
    }
    row.into_any_element()
}
