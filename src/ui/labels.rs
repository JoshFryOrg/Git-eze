//! Shared bits for drawing refs and clipped text: a ref label with its "where it exists" icons, and
//! a text cell that ends in an ellipsis and shows its full value in a tooltip.

use crate::ui::size::Radius as _;
use gpui_kit::component::Theme;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::zoom::px;

/// Each remote's picture on disk (the GitHub owner's), when loaded; others get a drawn circle.
pub type RemotePics = std::collections::HashMap<String, std::path::PathBuf>;

/// A remote's mark: its owner's picture when known, else a circle with the remote's initial.
pub fn remote_face(remote: &str, pics: &RemotePics, size: Pixels, theme: &Theme) -> AnyElement {
    if let Some(path) = pics.get(remote) {
        return img(path.clone())
            .size(size)
            .flex_none()
            .rounded_full()
            .into_any_element();
    }
    circle_badge(
        remote_initial(remote),
        size,
        theme.info,
        theme.background,
        0.62,
    )
}

/// A filled circle with a short text (an initial, initials) centred in it. One place for every
/// round badge: a flex box centres the text, and a line height equal to the circle's size keeps the
/// font's line spacing from pushing the glyphs low, whatever the font. `ratio` is the text size as a
/// share of the circle.
pub fn circle_badge(
    text: impl Into<SharedString>,
    size: Pixels,
    bg: Hsla,
    fg: Hsla,
    ratio: f32,
) -> AnyElement {
    div()
        .flex_none()
        .size(size)
        .rounded_full()
        .overflow_hidden()
        .bg(bg)
        .text_color(fg)
        .text_size(size * ratio)
        .line_height(size)
        .font_weight(FontWeight::BOLD)
        .flex()
        .items_center()
        .justify_center()
        // The text box is the circle itself, centred by `text_center`: a flex-centred box the
        // width of the measured glyphs sat a pixel right of the ring at small sizes.
        .child(
            div()
                .size(size)
                .flex_none()
                .text_center()
                .line_height(size)
                // When the glyphs cannot sit exactly centred, rounding puts them a pixel high,
                // never low (maintainer, 2026-12-18).
                .relative()
                .top(px(-0.5))
                .child(text.into()),
        )
        .into_any_element()
}
use crate::app::ref_labels::{Label, LabelKind, Place, remote_initial};

/// A text cell that never overflows its column: it clips with an ellipsis, and hovering shows the
/// full text. The parent must give it a width (a fixed `w`, or `flex_1` with `min_w_0`).
pub fn clip(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text: SharedString = text.into();
    clip_with_tip(id, text.clone(), text)
}

/// As [`clip`], with a different tooltip.
///
/// A tooltip that only repeats the text shows only when the text was cut short (maintainer,
/// 2026-12-17): a canvas behind the text measures it at paint time against the box it got, and
/// the tooltip reads that when the pointer rests on it. A different tooltip always shows.
pub fn clip_with_tip(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    tip: impl Into<SharedString>,
) -> Stateful<Div> {
    let (text, tip): (SharedString, SharedString) = (text.into(), tip.into());
    let repeats = text == tip;
    let cut = std::rc::Rc::new(std::cell::Cell::new(!repeats));
    let (measured, shown) = (text.clone(), cut.clone());
    let tooltip = crate::ui::menus::tip(tip);
    div()
        .id(id)
        .relative()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .when(repeats, |d| {
            d.child(
                canvas(
                    move |bounds, window, _| {
                        let style = window.text_style();
                        let size = style.font_size.to_pixels(window.rem_size());
                        let run = style.to_run(measured.len());
                        let width = window
                            .text_system()
                            .shape_line(measured.clone(), size, &[run], None)
                            .width;
                        cut.set(width > bounds.size.width + gpui_kit::px(0.5));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
        })
        .child(text)
        .tooltip(move |window, cx| {
            if shown.get() {
                tooltip(window, cx)
            } else {
                cx.new(|_| EmptyView).into()
            }
        })
}

/// As [`clip`] with no tooltip: for text that is known to fit, where a tooltip repeating it
/// is noise.
pub fn clip_plain(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text: SharedString = text.into();
    div()
        .id(id)
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .child(text)
}

/// Whether `text` at `font_px` surely fits in `avail_px`, from a generous average letter
/// width (0.65 em); used where the real width cannot be measured at build time. Errs towards
/// "may not fit", so a clipped text never loses its tooltip.
pub fn surely_fits(text: &str, font_px: f32, avail_px: f32) -> bool {
    text_width(text.chars().count(), font_px) <= avail_px
}

fn color(label: &Label, theme: &Theme) -> Hsla {
    match label.kind {
        LabelKind::Tag => theme.warning,
        LabelKind::Stash => theme.muted_foreground,
        LabelKind::Head => theme.primary,
        LabelKind::Worktree => theme.muted_foreground,
        LabelKind::Branch if label.places.contains(&Place::Local) => theme.success,
        LabelKind::Branch => theme.info,
    }
}

/// The icons for where a ref exists: a laptop for this computer, a lettered circle per remote, a
/// tag icon for tags, and a crossed-out cloud for a tag the remote does not have.
pub fn place_icons(label: &Label, theme: &Theme, pics: &RemotePics) -> Vec<AnyElement> {
    place_icons_in(label, theme, pics, color(label, theme))
}

/// [`place_icons`] in colour `c` (a filled chip draws them in its text colour).
fn place_icons_in(label: &Label, theme: &Theme, pics: &RemotePics, c: Hsla) -> Vec<AnyElement> {
    let mut out: Vec<AnyElement> = Vec::new();
    if label.kind == LabelKind::Stash {
        out.push(
            crate::ui::icons::inline(crate::ui::icons::STASH)
                .text_color(c)
                .into_any_element(),
        );
        return out;
    }
    if label.kind == LabelKind::Worktree {
        out.push(
            crate::ui::icons::inline(if label.home {
                crate::ui::icons::MAIN_FOLDER
            } else {
                crate::ui::icons::WORKTREE
            })
            .text_color(c)
            .into_any_element(),
        );
    } else if label.home {
        // Left of the local mark.
        out.push(
            crate::ui::icons::inline(crate::ui::icons::MAIN_FOLDER)
                .text_color(c)
                .into_any_element(),
        );
    }
    if label.kind == LabelKind::Tag {
        out.push(
            crate::ui::icons::inline(crate::ui::icons::TAG)
                .text_color(c)
                .into_any_element(),
        );
    }
    for p in &label.places {
        match p {
            Place::Local if label.kind == LabelKind::Branch => out.push(
                crate::ui::icons::inline(if label.in_worktree {
                    crate::ui::icons::WORKTREE
                } else {
                    crate::ui::icons::LOCAL
                })
                .text_color(c)
                .into_any_element(),
            ),
            Place::Local => {}
            Place::Remote(r) => out.push(remote_face(r, pics, px(13.), theme)),
        }
    }
    if label.local_only {
        out.push(
            crate::ui::icons::inline(crate::ui::icons::LOCAL_ONLY)
                .text_color(theme.muted_foreground)
                .into_any_element(),
        );
    }
    out
}

/// How much of a name a cut label always keeps, in ems of its text: about four letters and the
/// "…". Less is only dots (maintainer, 2026-12-23).
const NAME_MIN_EMS: f32 = 3.5;
/// A name this short is never cut: it takes about the room a cut one would.
const NAME_WHOLE: usize = 7;

/// The least of a name a tight chip keeps, in ems: about three letters and the "…".
const NAME_TIGHT_EMS: f32 = 2.5;
/// A name this short is whole even in a tight chip.
const NAME_TIGHT_WHOLE: usize = 3;

/// The room a chip has: its widest, its narrowest, and whether it is drawn tight.
#[derive(Clone, Copy)]
pub struct ChipRoom {
    pub max: Pixels,
    pub min: Pixels,
    /// Closer padding and a shorter name, so its marks stay in a narrow column.
    pub tight: bool,
}

impl ChipRoom {
    /// A chip free to grow to `max`.
    pub fn wide(max: Pixels) -> Self {
        Self {
            max,
            min: px(0.),
            tight: false,
        }
    }

    /// The first label of a graph row: `avail` is the room left beside the row's other parts, in
    /// a column `width` wide (unzoomed pixels, `em` the text size).
    pub fn in_column(label: &Label, avail: f32, width: f32, em: f32) -> Self {
        let tight = chip_need(label, em, false) > avail;
        Self {
            max: px(width),
            min: px(if tight {
                chip_need(label, em, true)
            } else {
                0.
            }),
            tight,
        }
    }
}

/// The least width that shows all of a label's marks beside a readable piece of its name
/// (unzoomed pixels). The marks say where a branch is, so they never give way: the chip tightens
/// and the name shortens instead (maintainer, 2026-12-26).
pub fn chip_need(label: &Label, em: f32, tight: bool) -> f32 {
    // Padding and border, then each mark with the gap before it.
    const MARK: f32 = 17.;
    const GAP: f32 = 4.;
    let (frame, ems) = if tight {
        (10., NAME_TIGHT_EMS)
    } else {
        (18., NAME_MIN_EMS)
    };
    let own = matches!(
        label.kind,
        LabelKind::Tag | LabelKind::Worktree | LabelKind::Stash
    );
    // Only a branch draws a mark for this computer; a stash draws its own alone.
    let places = label.places.iter().filter(|p| match p {
        Place::Local => label.kind == LabelKind::Branch,
        Place::Remote(_) => label.kind != LabelKind::Stash,
    });
    let marks = places.count()
        + usize::from(own)
        + usize::from(label.local_only)
        + usize::from(label.is_head)
        + usize::from(label.elsewhere.is_some() && !label.in_worktree);
    let counts: f32 = [
        label.ahead as usize,
        label.behind as usize,
        label.elsewhere_changes,
    ]
    .iter()
    .filter(|n| **n > 0)
    .map(|n| text_width(n.to_string().len() + 1, em) + GAP)
    .sum();
    let name = text_width(label.text.chars().count(), em).min(ems * em);
    frame + marks as f32 * MARK + counts + name
}

/// A generous guess at the width of `chars` letters at text size `em`.
pub fn text_width(chars: usize, em: f32) -> f32 {
    chars as f32 * em * 0.65
}

/// One ref label: icons, the name (clipped), and ↑/↓ counts for a local branch off its upstream.
/// `room` bounds its width so a long name ends in an ellipsis after its first letters;
/// `switching` puts a spinner in the tick's place. It has no tooltip of its own: it is for the graph's refs cell, whose hover opens a panel that
/// already shows every full name (a tooltip there opened on top of that panel).
pub fn label_chip_plain(
    id: impl Into<ElementId>,
    label: &Label,
    theme: &Theme,
    pics: &RemotePics,
    room: ChipRoom,
    tint: Option<Hsla>,
    switching: bool,
) -> Div {
    // In the graph a label wears its lane's colour (border, wash and icons); the name stays in
    // the text colour so it reads at AA on any lane.
    let c = tint.unwrap_or_else(|| color(label, theme));
    let mut counts = String::new();
    if label.ahead > 0 {
        counts.push_str(&format!("↑{}", label.ahead));
    }
    if label.behind > 0 {
        counts.push_str(&format!("↓{}", label.behind));
    }
    let mark_color = if label.is_head {
        on_color(c)
    } else {
        theme.foreground
    };
    let mut marks = place_icons_in(label, theme, pics, mark_color);
    // One tree per label: "held by another worktree" only when it is not already marked as the
    // worktree open here, and none for the main folder, which has its home mark.
    if label.elsewhere.is_some() && !label.in_worktree && !label.home {
        marks.push(
            crate::ui::icons::inline(crate::ui::icons::WORKTREE)
                .flex_none()
                .into_any_element(),
        );
    }
    div()
        .flex()
        .flex_none()
        .min_w(room.min)
        .max_w(room.max)
        .items_center()
        .gap_1()
        .map(|d| if room.tight { d.px_1() } else { d.px_2() })
        .radius_row()
        .text_xs()
        .border_1()
        .border_color(c)
        // The checked-out branch is filled with its colour and ticked, so it stands out among
        // the other labels (the maintainer's reference, 2026-12-18).
        .bg(if label.is_head {
            c
        } else {
            chip_fill(c, theme)
        })
        .text_color(if label.is_head {
            on_color(c)
        } else {
            theme.foreground
        })
        .when(label.is_head, |d| {
            d.font_weight(FontWeight::BOLD).child(if switching {
                crate::ui::pattern::spinner_in(on_color(c)).into_any_element()
            } else {
                crate::ui::icons::inline(crate::ui::icons::CURRENT)
                    .flex_none()
                    .into_any_element()
            })
        })
        // The tick, then the text, then every other icon and count at the chip's end
        // (maintainer, 2026-12-18).
        .child(
            div()
                .id(id)
                .debug_selector(|| format!("label-{}", label.text))
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .map(|d| {
                    let (whole, ems) = if room.tight {
                        (NAME_TIGHT_WHOLE, NAME_TIGHT_EMS)
                    } else {
                        (NAME_WHOLE, NAME_MIN_EMS)
                    };
                    if label.text.chars().count() <= whole {
                        d.flex_none()
                    } else {
                        d.flex_1().min_w(theme.font_size * 0.75 * ems)
                    }
                })
                .child(label.text.clone()),
        )
        .when(!counts.is_empty(), |d| {
            d.child(div().flex_none().child(counts))
        })
        .when(!marks.is_empty(), |d| {
            d.child(
                div()
                    .debug_selector(|| format!("marks-{}", label.text))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .children(marks),
            )
        })
        // Work in flight in the other worktree: its changed-file count, as on the WIP row.
        .when(label.elsewhere_changes > 0, |d| {
            d.child(
                div()
                    .flex_none()
                    .text_color(theme.yellow)
                    .child(format!("✎{}", label.elsewhere_changes)),
            )
        })
}

/// A label's own fill: a solid, deep shade of its colour in a dark theme and a pale one in a
/// light theme, so the name in the text colour reads clearly on it (maintainer, 2026-12-18).
pub fn chip_fill(c: Hsla, theme: &Theme) -> Hsla {
    let dark = theme.mode.is_dark();
    gpui::hsla(c.h, c.s.min(0.65), if dark { 0.24 } else { 0.90 }, 1.)
}

/// Black or white, whichever reads at AA on a filled chip of `c` (maintainer, 2026-12-18:
/// "text is quite hard to read" on the tinted fills).
pub fn on_color(c: Hsla) -> Hsla {
    let rgb = c.to_rgb();
    let lin = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = 0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b);
    if lum > 0.179 {
        gpui::black()
    } else {
        gpui::white()
    }
}

/// A provider label's chip colours (D7): its own colour as a fill deep in a dark theme and pale
/// in a light one, with black or white text, whichever reads. `None` when `hex` is not six hex
/// digits (the chip keeps the theme's plain look).
pub fn provider_label_look(hex: &str, dark: bool) -> Option<(Hsla, Hsla)> {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    let c: Hsla = gpui::rgb(n).into();
    let fill = gpui::hsla(c.h, c.s.min(0.65), if dark { 0.24 } else { 0.90 }, 1.);
    Some((fill, on_color(fill)))
}

/// WCAG contrast of two colours (1 to 21).
pub fn contrast(a: Hsla, b: Hsla) -> f32 {
    let lum = |c: Hsla| {
        let rgb = c.to_rgb();
        let lin = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::{chip_need, contrast, on_color, provider_label_look, surely_fits};

    #[test]
    fn every_provider_label_colour_reads_at_aa_in_both_themes() {
        // Every hue at many saturations and lightnesses, as providers let users pick any.
        for r in (0..=255u32).step_by(17) {
            for g in (0..=255u32).step_by(17) {
                for b in (0..=255u32).step_by(17) {
                    let hex = format!("{:06x}", (r << 16) | (g << 8) | b);
                    for dark in [true, false] {
                        let (fill, text) = provider_label_look(&hex, dark).unwrap();
                        assert!(
                            contrast(fill, text) >= 4.5,
                            "#{hex} in {} reads at {:.2}",
                            if dark { "Dark" } else { "Light" },
                            contrast(fill, text)
                        );
                    }
                }
            }
        }
        assert!(provider_label_look("nope", true).is_none());
        assert!(provider_label_look("#d73a4a", false).is_some());
    }

    #[test]
    fn filled_chips_pick_the_readable_text_colour() {
        assert_eq!(
            on_color(gpui_kit::hsla(0.15, 0.9, 0.6, 1.)),
            gpui_kit::black()
        );
        assert_eq!(
            on_color(gpui_kit::hsla(0.66, 0.8, 0.3, 1.)),
            gpui_kit::white()
        );
    }

    #[test]
    fn the_narrowest_column_holds_every_mark_of_the_checked_out_branch() {
        use crate::app::ref_labels::{LabelKind, Place, head_label};
        let mut l = head_label("c");
        l.kind = LabelKind::Branch;
        l.text = "feature/long-name".into();
        l.places = vec![Place::Local, Place::Remote("origin".into())];
        let need = chip_need(&l, 12., true);
        // The cell pads its left edge by 4.
        assert!(need + 4. <= crate::ui::layout::REFS_MIN, "{need}");
        assert!(need < chip_need(&l, 12., false));
        l.text = "v1".into();
        assert!(chip_need(&l, 12., true) < need, "a short name needs less");
        let branch = chip_need(&l, 12., true);
        l.kind = LabelKind::Tag;
        l.places = vec![Place::Local];
        assert_eq!(branch - chip_need(&l, 12., true), 17., "a tag has one icon");
    }

    #[test]
    fn short_titles_fit_and_long_ones_may_not() {
        assert!(surely_fits("LOCAL (3)", 12., 120.));
        assert!(!surely_fits(
            "PULL REQUESTS waiting for your review (12)",
            12.,
            120.
        ));
    }
}
