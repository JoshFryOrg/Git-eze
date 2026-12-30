//! The drawn part of a preview: images, a font's sample and a PDF's first pages, with the ways
//! of comparing the two versions and the strip that picks the page.

use super::*;
use crate::app::file_preview::pdf_render::{self, Bitmap, PageChange, Pages};
use crate::app::file_preview::{ImageFormat, font};
use crate::ui::zoom::px;
use gpui_kit::component::Theme;

/// One picture ready to draw.
pub(in crate::ui::tab) struct Picture {
    /// `None` when its bytes would not decode.
    pub(in crate::ui::tab) image: Option<Arc<RenderImage>>,
    /// Its size in pixels, when known before drawing.
    size: Option<(u32, u32)>,
}

/// One version's pictures: a PDF's drawn pages, or the one picture of an image or a font.
#[derive(Default)]
pub(in crate::ui::tab) struct Drawn {
    pub(in crate::ui::tab) pages: Vec<Picture>,
    /// The small pictures of a PDF's pages, for the strip.
    thumbs: Vec<Picture>,
    /// How many pages the version has; more than `pages` when only the first were drawn.
    total: usize,
}

/// Every picture of one preview. gpui keeps a drawn picture in memory and in the window's texture
/// store until told to let go, so these are held by an entity of their own whose release does
/// that, whichever way the preview closes.
#[derive(Default)]
pub(in crate::ui::tab) struct Pictures {
    /// `None` while they are being drawn.
    pub(in crate::ui::tab) sides: Option<[Drawn; 2]>,
    /// How each PDF page compares, when both versions drew.
    pub(in crate::ui::tab) changes: Vec<PageChange>,
    /// The last picture of a playing video.
    pub(super) video: Option<Arc<RenderImage>>,
}

impl Pictures {
    pub(super) fn new(cx: &mut Context<Tab>) -> Entity<Pictures> {
        cx.new(|cx| {
            cx.on_release(|this: &mut Pictures, cx| {
                let sides = this.sides.take().into_iter().flatten();
                let pictures = sides.flat_map(|d| d.pages.into_iter().chain(d.thumbs));
                for image in pictures.filter_map(|p| p.image).chain(this.video.take()) {
                    cx.drop_image(image, None);
                }
            })
            .detach();
            Pictures::default()
        })
    }

    pub(in crate::ui::tab) fn fill(
        &mut self,
        (sides, changes): ([Drawn; 2], Vec<PageChange>),
        cx: &mut Context<Self>,
    ) {
        self.sides = Some(sides);
        self.changes = changes;
        cx.notify();
    }

    fn page_count(&self) -> usize {
        self.sides
            .iter()
            .flatten()
            .map(|d| d.pages.len())
            .max()
            .unwrap_or(0)
    }

    /// The page to show: the one picked, else the first that differs, else the first.
    pub(in crate::ui::tab) fn page(&self, picked: Option<usize>) -> usize {
        let differs = |c: &PageChange| !matches!(c, PageChange::Same | PageChange::Unknown);
        picked
            .or_else(|| self.changes.iter().position(differs))
            .unwrap_or(0)
            .min(self.page_count().saturating_sub(1))
    }
}

/// gpui's format for an image kind.
fn gpui_format(f: ImageFormat) -> gpui_kit::ImageFormat {
    match f {
        ImageFormat::Png => gpui_kit::ImageFormat::Png,
        ImageFormat::Jpeg => gpui_kit::ImageFormat::Jpeg,
        ImageFormat::Gif => gpui_kit::ImageFormat::Gif,
        ImageFormat::Webp => gpui_kit::ImageFormat::Webp,
        ImageFormat::Bmp => gpui_kit::ImageFormat::Bmp,
        ImageFormat::Tiff => gpui_kit::ImageFormat::Tiff,
        ImageFormat::Ico => gpui_kit::ImageFormat::Ico,
        ImageFormat::Svg => gpui_kit::ImageFormat::Svg,
    }
}

fn decode(
    format: ImageFormat,
    bytes: Vec<u8>,
    size: Option<(u32, u32)>,
    svg: &SvgRenderer,
) -> Picture {
    let image = gpui_kit::Image::from_bytes(gpui_format(format), bytes)
        .to_image_data(svg.clone())
        .map_err(|e| tracing::debug!("picture not decoded: {e}"))
        .ok();
    Picture { image, size }
}

/// A PDF side's first pages through PDFium; `None` when it is not a whole PDF, will not draw or
/// the library is missing (the page-count line stays the preview).
fn pdf_pages(side: &Option<Result<Loaded, ReadError>>) -> Option<Pages> {
    let l = side.as_ref()?.as_ref().ok()?;
    if l.side.kind != Kind::Pdf || !l.side.complete {
        return None;
    }
    pdf_render::first_pages(&l.blob.bytes)
        .map_err(|e| tracing::debug!("PDF pages not drawn: {e:?}"))
        .ok()
}

/// The one picture of an image or a font read whole.
fn single(side: &Option<Result<Loaded, ReadError>>, svg: &SvgRenderer) -> Option<Picture> {
    let l = side.as_ref()?.as_ref().ok().filter(|l| l.side.complete)?;
    match l.side.kind {
        Kind::Image(f) => {
            let size = match l.side.detail {
                Detail::Image { width, height } => Some((width, height)),
                _ => None,
            };
            Some(decode(f, l.blob.bytes.clone(), size, svg))
        }
        Kind::Font(_) => {
            let s = font::sample(&l.blob.bytes)?;
            Some(decode(
                ImageFormat::Svg,
                s.svg,
                Some((s.width, s.height)),
                svg,
            ))
        }
        _ => None,
    }
}

/// Draws both sides. Blocks: run it off the UI thread.
pub(super) fn draw(pair: &Pair, svg: SvgRenderer) -> ([Drawn; 2], Vec<PageChange>) {
    draw_with(pair, pdf_pages(&pair.old), pdf_pages(&pair.new), svg)
}

/// [`draw`], given each side's PDF pages.
pub(in crate::ui::tab) fn draw_with(
    pair: &Pair,
    old: Option<Pages>,
    new: Option<Pages>,
    svg: SvgRenderer,
) -> ([Drawn; 2], Vec<PageChange>) {
    let changes = match (&old, &new) {
        (Some(o), Some(n)) => pdf_render::compare(o, n),
        _ => Vec::new(),
    };
    let bitmap = |b: Bitmap| decode(ImageFormat::Bmp, b.bmp, Some((b.width, b.height)), &svg);
    let side = |pages: Option<Pages>, side| match pages {
        Some(p) => {
            let total = p.total;
            let (pages, thumbs) = p
                .pages
                .into_iter()
                .map(|p| (bitmap(p.full), bitmap(p.thumb)))
                .unzip();
            Drawn {
                pages,
                thumbs,
                total,
            }
        }
        None => Drawn {
            pages: single(side, &svg).into_iter().collect(),
            ..Drawn::default()
        },
    };
    ([side(old, &pair.old), side(new, &pair.new)], changes)
}

const MAX_W: f32 = 640.;
const MAX_H: f32 = 420.;
/// The longest side of a page in the strip.
const THUMB: f32 = 80.;

/// One side of the page being shown: its picture, or why there is none.
struct Shown<'a> {
    picture: Option<&'a Picture>,
    label: &'static str,
    /// What to say in the picture's place.
    missing: &'static str,
}

impl Shown<'_> {
    fn size(&self) -> Option<(u32, u32)> {
        self.picture.and_then(|p| p.size)
    }

    fn has_image(&self) -> bool {
        self.picture.is_some_and(|p| p.image.is_some())
    }

    /// The picture at `w` by `h`, or the words in its place.
    fn body(&self, size: Option<(f32, f32)>, theme: &Theme) -> AnyElement {
        let Some(image) = self.picture.and_then(|p| p.image.clone()) else {
            return div()
                .text_color(theme.muted_foreground)
                .child(self.missing)
                .into_any_element();
        };
        let image = img(image).object_fit(ObjectFit::Contain);
        match size {
            Some((w, h)) => image.w(px(w)).h(px(h)).flex_none(),
            None => image.max_w_full().max_h(px(MAX_H)),
        }
        .into_any_element()
    }
}

impl Tab {
    /// Old and new pictures: side by side, swiped or as an onion skin.
    pub(super) fn render_pictures(
        &self,
        view: &FileView,
        pair: &Pair,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let pictures = view.pictures.read(cx);
        let Some(sides) = pictures.sides.as_ref() else {
            let drawable = [&pair.old, &pair.new]
                .into_iter()
                .filter_map(|s| s.as_ref()?.as_ref().ok())
                .any(|l| {
                    let k = l.side.kind;
                    l.side.complete && (k.is_image() || k.is_font() || k == Kind::Pdf)
                });
            return drawable
                .then(|| crate::ui::pattern::loading(s::LOADING, cx).into_any_element());
        };
        if pictures.page_count() == 0 {
            return None;
        }
        let page = pictures.page(view.page);
        let labels = view.target.labels();
        let shown = |ix: usize, there: bool, label| {
            let d = &sides[ix];
            let absent = !there || (d.total > 0 && page >= d.total);
            Shown {
                picture: d.pages.get(page),
                label,
                missing: if absent {
                    s::FP_NONE.get()
                } else {
                    s::FP_NOT_DRAWN.get()
                },
            }
        };
        let old = shown(0, pair.old.is_some(), labels.0);
        let new = shown(1, pair.new.is_some(), labels.1);
        let both = old.picture.is_some() && new.picture.is_some();
        let compared = if both && view.mode != Compare::SideBySide {
            render_stage(view, &old, &new, &theme, cx)
        } else {
            render_side_by_side(&old, &new, &theme)
        };
        let strip = render_strip(view, pictures, sides, page, &theme, cx);
        let col = div().flex().flex_col().gap_2().pt_2().children(strip);
        Some(
            col.when(both, |d| d.child(render_modes(view, cx)))
                .child(compared)
                .into_any_element(),
        )
    }
}

/// The three ways of comparing.
fn render_modes(view: &FileView, cx: &Context<Tab>) -> Div {
    let button = |id: &'static str, m: Compare, label: &'static str| {
        let target = view.target.clone();
        crate::ui::button::choice(
            view.target.id(id),
            view.mode == m,
            crate::ui::button::Size::Small,
        )
        .label(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(v) = this.file_view_mut(&target) {
                v.mode = m;
                cx.notify();
            }
        }))
    };
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(button(
            "fp-side",
            Compare::SideBySide,
            s::FP_SIDE_BY_SIDE.get(),
        ))
        .child(button("swipe", Compare::Swipe, s::FP_SWIPE.get()))
        .child(button("onion", Compare::Onion, s::FP_ONION.get()))
}

/// A PDF's drawn pages in small, each naming how it differs; picking one shows it on both sides.
/// Nothing for a single page.
fn render_strip(
    view: &FileView,
    pictures: &Pictures,
    sides: &[Drawn; 2],
    page: usize,
    theme: &Theme,
    cx: &Context<Tab>,
) -> Option<AnyElement> {
    let count = pictures.page_count();
    let total = sides.iter().map(|d| d.total).max().unwrap_or(0);
    if total < 2 {
        return None;
    }
    let mut strip = div().flex().flex_wrap().gap_2();
    for ix in 0..count {
        // The newer version's page, or the older's where it was removed.
        let thumb = sides[1].thumbs.get(ix).or(sides[0].thumbs.get(ix));
        let change = pictures.changes.get(ix).copied();
        let letter = match change {
            Some(PageChange::Changed) => "M",
            Some(PageChange::Added) => "A",
            Some(PageChange::Removed) => "D",
            _ => "",
        };
        let pick = {
            let target = view.target.clone();
            move |this: &mut Tab, _: &ClickEvent, _: &mut Window, cx: &mut Context<Tab>| {
                if let Some(v) = this.file_view_mut(&target) {
                    v.page = Some(ix);
                    cx.notify();
                }
            }
        };
        let picture = thumb.and_then(|t| {
            let (w, h) = t.size?;
            let (w, h) = fit(w, h, THUMB, THUMB);
            Some(img(t.image.clone()?).w(px(w)).h(px(h)).flex_none())
        });
        strip = strip.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .id(view.target.id(&format!("thumb-{ix}")))
                        .cursor_pointer()
                        .h(px(THUMB + 4.))
                        .flex()
                        .items_center()
                        .border_2()
                        .border_color(if ix == page {
                            theme.primary
                        } else {
                            theme.border
                        })
                        .when(ix != page, |d| {
                            d.hover(|d| d.border_color(theme.muted_foreground))
                        })
                        .children(picture)
                        .on_click(cx.listener(pick.clone())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .when(!letter.is_empty(), |d| {
                            d.child(crate::ui::status::mark(letter, theme))
                        })
                        .child(
                            crate::ui::button::choice(
                                view.target.id(&format!("page-{ix}")),
                                ix == page,
                                crate::ui::button::Size::Small,
                            )
                            .label(s::fp_page(ix + 1, change))
                            .tooltip(s::FP_PAGE_TIP)
                            .on_click(cx.listener(pick)),
                        ),
                ),
        );
    }
    let same =
        !pictures.changes.is_empty() && pictures.changes.iter().all(|c| *c == PageChange::Same);
    let note = |text: String| {
        div()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(text)
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(strip)
            .when(same, |d| d.child(note(s::FP_PAGES_SAME.into())))
            .when(count < total, |d| {
                d.child(note(s::fp_first_pages(count, total)))
            })
            .into_any_element(),
    )
}

fn render_side_by_side(old: &Shown, new: &Shown, theme: &Theme) -> AnyElement {
    let one = |side: &Shown| {
        let size = side.size().map(|(w, h)| fit(w, h, MAX_W / 2., MAX_H));
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(side.label),
            )
            .child(
                // An edge, so that a white page shows where it ends on a light background.
                div()
                    .self_start()
                    .max_w_full()
                    .when(side.has_image(), |d| {
                        d.border_1().border_color(theme.border)
                    })
                    .child(side.body(size, theme)),
            )
    };
    div()
        .flex()
        .gap_3()
        .child(one(old))
        .child(one(new))
        .into_any_element()
}

/// The two versions on top of each other, with the slider that swipes or fades between them.
fn render_stage(view: &FileView, old: &Shown, new: &Shown, theme: &Theme, cx: &App) -> AnyElement {
    let (w, h) = new
        .size()
        .or(old.size())
        .map_or((MAX_W, MAX_H), |(w, h)| fit(w, h, MAX_W, MAX_H));
    let v = view.slider.read(cx).value().start() / 100.;
    let swipe = view.mode == Compare::Swipe;
    // Each version is fitted to the stage by its own shape and centred in a clipped box the
    // stage's size: an `img` given the stage's box grows to its own aspect ratio (a 160x120
    // picture on a 200x120 stage drew taller than the stage).
    let sized = |side: &Shown| {
        let size = side.size().map_or((w, h), |(a, b)| fit(a, b, w, h));
        div()
            .w(px(w))
            .h(px(h))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .child(side.body(Some(size), theme))
    };
    let stage = div()
        .relative()
        .w(px(w))
        .h(px(h))
        .flex_none()
        .bg(theme.muted)
        .overflow_hidden()
        .child(div().absolute().top_0().left_0().child(sized(old)));
    let stage = if swipe {
        stage
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(w * v))
                    .h(px(h))
                    .overflow_hidden()
                    .child(div().absolute().top_0().left_0().child(sized(new))),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px((w * v - 1.).max(0.)))
                    .w(px(2.))
                    .h(px(h))
                    .bg(theme.primary),
            )
    } else {
        stage.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .opacity(v)
                .child(sized(new)),
        )
    };
    let (left, right) = if swipe {
        (new.label, old.label)
    } else {
        (old.label, new.label)
    };
    let label = |t: &'static str| {
        div()
            .flex_none()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(t)
    };
    let slider = Slider::new(&view.slider)
        .horizontal()
        .accessibility_label(if swipe { s::FP_SWIPE } else { s::FP_ONION });
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .self_start()
                .border_1()
                .border_color(theme.border)
                .child(stage),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w(px(w.max(200.)))
                .child(label(left))
                .child(div().flex_1().child(slider))
                .child(label(right)),
        )
        .into_any_element()
}
