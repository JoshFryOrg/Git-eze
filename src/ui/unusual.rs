//! Draws a line of text with its invisible and unusual characters (N2k, `app::unusual`) as small
//! boxes outlined in the theme's warning colour, each holding a short label ("ZWSP", "U+202E")
//! and naming the character and its code point in a tooltip. The one way every view (diff, blame,
//! file view) shows them; the text itself is never changed, so copying and staging still use
//! the real characters.

use std::ops::Range;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::unusual;
use crate::ui::size::Radius as _;
use crate::ui::strings as s;

/// `text` with `highlights` (byte ranges into `text`), its unusual characters boxed when `show`
/// is on. With nothing to box it is a plain `StyledText`, as before.
pub fn line(
    id: impl Into<SharedString>,
    text: SharedString,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    show: bool,
    cx: &App,
) -> AnyElement {
    let found = if show {
        unusual::find(&text)
    } else {
        Vec::new()
    };
    if found.is_empty() {
        return StyledText::new(text)
            .with_highlights(highlights)
            .into_any_element();
    }
    let id: SharedString = id.into();
    let theme = cx.theme();
    let mut row = div().flex().flex_none().items_center();
    for (range, which) in unusual::pieces(text.len(), &found) {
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
                row = row.child(
                    StyledText::new(SharedString::from(text[range.clone()].to_string()))
                        .with_highlights(inside),
                );
            }
            Some(i) => {
                let f = &found[i];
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
                        .child(s::unusual_label(f.kind, f.ch))
                        .tooltip(crate::ui::menus::tip(s::unusual_name(f.kind, f.ch))),
                );
            }
        }
    }
    row.into_any_element()
}
