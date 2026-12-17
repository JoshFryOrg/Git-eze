//! File previews in the diff panel (plan `file-preview`): a binary change shows what each side
//! is (kind, size, and whatever its summary learned) instead of "no changes". Both sides are
//! read and summarised off the UI thread (`app::file_preview::load::load_pair`); a newer
//! selection drops an older read's answer.

use super::*;
use crate::app::file_preview::ImageFormat;
use crate::app::file_preview::load::{Loaded, Pair, ReadError};
use crate::app::file_preview::pdf_render;
use crate::app::file_preview::playback::{self, Command, Player, Status};
use crate::app::file_preview::{Detail, Kind, Side};
use crate::git::lfs::human_size;
use crate::ui::zoom::px;
use gpui_kit::component::slider::{Slider, SliderState};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// How two versions of an image are compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Compare {
    SideBySide,
    /// The new version over the old, cut at a divider the slider moves.
    Swipe,
    /// The new version over the old, see-through by the slider's amount.
    Onion,
}

/// Where a preview is shown, and so where its two sides come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// The diff panel, for this change.
    Diff(PatchSource),
    /// The binary-conflict card for this path: the current (stage 2) and incoming (stage 3)
    /// versions.
    Conflict(String),
}

impl Target {
    /// The prefix of this preview's element ids, so two previews never share one.
    fn prefix(&self) -> &'static str {
        match self {
            Target::Diff(_) => "fp",
            Target::Conflict(_) => "fpc",
        }
    }

    fn id(&self, what: &str) -> ElementId {
        ElementId::Name(format!("{}-{what}", self.prefix()).into())
    }

    /// The labels of the two sides.
    fn labels(&self) -> (&'static str, &'static str) {
        match self {
            Target::Diff(_) => (s::IMAGE_BEFORE, s::IMAGE_AFTER),
            Target::Conflict(_) => (s::OURS, s::THEIRS),
        }
    }
}

/// Where the two sides of a preview come from.
fn target_sides(
    target: &Target,
) -> (
    Option<crate::app::file_preview::load::At>,
    Option<crate::app::file_preview::load::At>,
) {
    use crate::app::file_preview::load::{Source, sides};
    match target {
        Target::Diff(src) => sides(src),
        // `:2:path` and `:3:path`: the staging area's current and incoming versions.
        Target::Conflict(path) => (
            Some((Source::Rev(":2".into()), path.clone())),
            Some((Source::Rev(":3".into()), path.clone())),
        ),
    }
}

/// What the diff panel (or a binary conflict) shows for a previewed file.
pub(super) struct FileView {
    pub(super) target: Target,
    /// Both sides, once read.
    pub(super) pair: Option<Pair>,
    /// git saw the change as binary (no diff text to show under the preview).
    pub(super) binary: bool,
    /// Each side's picture, for an image whose bytes were read whole.
    images: [Option<Arc<gpui_kit::Image>>; 2],
    /// Each side's drawn first page's size, for a PDF drawn through PDFium.
    page_dims: [Option<(u32, u32)>; 2],
    pub(super) mode: Compare,
    /// The swipe divider's place, or the onion skin's amount, 0 to 100.
    pub(super) slider: Entity<SliderState>,
    _slider_sub: Subscription,
    /// A video side playing inside the preview.
    video: Option<VideoView>,
}

/// One side of a video playing in the preview (`app::file_preview::playback`).
struct VideoView {
    /// 0 for the old side, 1 for the new.
    side: usize,
    /// `None` while the stored version is being copied out.
    player: Option<Player>,
    picture: Option<Arc<RenderImage>>,
    /// The number of the last picture drawn.
    seen: u64,
    status: Status,
    /// Where the progress bar was last drawn, for a click on it.
    bar: Rc<Cell<Bounds<Pixels>>>,
    /// Set by a command: keep drawing until the picture it changes arrives (a paused seek draws
    /// one new picture), or this moment passes.
    redraw_until: Option<std::time::Instant>,
    /// Copies the stored version out and starts the player.
    _start: Task<()>,
}

/// A decoded picture as gpui draws it (BGRA already).
fn render_image(f: &playback::Frame) -> Option<Arc<RenderImage>> {
    let buf = ::image::RgbaImage::from_raw(f.width, f.height, f.bgra.clone())?;
    Some(Arc::new(RenderImage::new(vec![::image::Frame::new(buf)])))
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

/// The picture for one side, when it is a whole image.
fn picture(side: &Option<Result<Loaded, ReadError>>) -> Option<Arc<gpui_kit::Image>> {
    let l = side.as_ref()?.as_ref().ok()?;
    match l.side.kind {
        Kind::Image(f) if l.side.complete => Some(Arc::new(gpui_kit::Image::from_bytes(
            gpui_format(f),
            l.blob.bytes.clone(),
        ))),
        _ => None,
    }
}

/// The size to draw an image of `w` by `h` within `max_w` by `max_h`: shrunk to fit, and small
/// icons enlarged up to four times so they can be seen. Pure.
pub(super) fn fit(w: u32, h: u32, max_w: f32, max_h: f32) -> (f32, f32) {
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    let scale = (max_w / w).min(max_h / h).min(4.);
    (w * scale, h * scale)
}

/// A PDF side's first page drawn through PDFium, off the UI thread; `None` when it is not a
/// whole PDF or the library is missing (the page-count line stays the preview).
fn pdf_page(side: &Option<Result<Loaded, ReadError>>) -> Option<pdf_render::Page> {
    let l = side.as_ref()?.as_ref().ok()?;
    if l.side.kind != Kind::Pdf || !l.side.complete {
        return None;
    }
    match pdf_render::first_page(&l.blob.bytes) {
        Ok(p) => Some(p),
        Err(pdf_render::RenderError::NoLibrary) => None,
        Err(pdf_render::RenderError::Failed(e)) => {
            tracing::debug!("PDF page not drawn: {e}");
            None
        }
    }
}

/// The image size of a side, from its header.
fn dims(side: &Option<Result<Loaded, ReadError>>) -> Option<(u32, u32)> {
    match side.as_ref()?.as_ref().ok()?.side.detail {
        Detail::Image { width, height } => Some((width, height)),
        _ => None,
    }
}

/// Whether a file at `path` gets the preview: a binary change, or a kind it draws whatever git
/// thinks of its bytes. Pure.
pub(super) fn wants_preview(path: &str, binary: bool) -> bool {
    binary || crate::app::file_preview::kind::by_extension(path).is_some()
}

/// One side's summary in plain words: "PNG image, 12.0 KB". Pure.
pub(super) fn side_line(side: &Side) -> String {
    let mut parts = vec![s::fp_kind(side.kind), human_size(side.size)];
    match &side.detail {
        Detail::Lfs { size, .. } => {
            parts.push(format!("{} {}", s::FP_LFS_OBJECT, human_size(*size)))
        }
        Detail::Image { width, height } => parts.push(format!("{width}×{height}")),
        Detail::Archive(Ok(l)) => parts.push(s::fp_files(l.entries.len(), l.cut_short)),
        Detail::Archive(Err(e)) => parts.push(s::fp_archive_error(*e).to_string()),
        Detail::Video(v) => {
            if let Some(ms) = v.duration_ms {
                parts.push(duration(ms));
            }
            if let (Some(w), Some(h)) = (v.width, v.height) {
                parts.push(format!("{w}×{h}"));
            }
        }
        Detail::Pdf(p) => {
            if let Some(n) = p.pages {
                parts.push(s::fp_pages(n));
            }
            if let Some(t) = &p.title {
                parts.push(format!("“{t}”"));
            }
        }
        Detail::None => {}
    }
    parts.join(", ")
}

/// A length as `m:ss`, or `h:mm:ss` from an hour. Pure.
pub(super) fn duration(ms: u64) -> String {
    let secs = ms / 1000;
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Whether drawing this side needs the whole file (an image, an archive), so a side past the cap
/// offers "Preview anyway". Pure.
pub(super) fn needs_whole(side: &Side) -> bool {
    !side.complete && (side.kind.is_image() || side.kind.is_archive() || side.kind == Kind::Pdf)
}

fn read_error(e: &ReadError) -> String {
    match e {
        ReadError::Git(e) => format!("{}: {e}", s::FP_READ_FAILED),
        ReadError::File(r) => s::edit_refusal(r),
    }
}

impl Tab {
    /// The preview shown for `target`, if it is still the one on screen.
    pub(super) fn file_view_mut(&mut self, target: &Target) -> Option<&mut FileView> {
        match target {
            Target::Diff(src) => {
                if self.diff_open.as_ref() != Some(src) {
                    return None;
                }
                match self.diff_extra.as_mut() {
                    Some(worktrees::DiffExtra::File(v)) if &v.target == target => Some(v.as_mut()),
                    _ => None,
                }
            }
            Target::Conflict(path) => self
                .conflict
                .as_mut()
                .filter(|c| &c.path == path)
                .and_then(|c| c.preview.as_mut())
                .filter(|v| &v.target == target),
        }
    }

    /// Reads both sides for the preview at `target`, past the cap when `anyway`.
    pub(super) fn load_file_view(
        &mut self,
        target: Target,
        anyway: bool,
        binary: bool,
        cx: &mut Context<Self>,
    ) {
        use crate::app::file_preview::load::load_pair_at;
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        let mode = self
            .file_view_mut(&target)
            .map_or(Compare::SideBySide, |v| v.mode);
        let slider = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(1.)
                .default_value(50.)
        });
        let sub = cx.observe(&slider, |_, _, cx| cx.notify());
        let view = FileView {
            target: target.clone(),
            pair: None,
            binary,
            images: [None, None],
            page_dims: [None, None],
            mode,
            slider,
            _slider_sub: sub,
            video: None,
        };
        if let Some(old) = self.file_view_mut(&target) {
            let gone = old.video.take().and_then(|v| v.picture);
            if let Some(p) = gone {
                cx.drop_image(p, None);
            }
        }
        let (old, new) = target_sides(&target);
        match &target {
            Target::Diff(_) => self.diff_extra = Some(worktrees::DiffExtra::File(Box::new(view))),
            Target::Conflict(path) => {
                let Some(ed) = self.conflict.as_mut().filter(|c| &c.path == path) else {
                    return;
                };
                ed.preview = Some(view);
            }
        }
        cx.spawn(async move |this, cx| {
            let pair = cx
                .background_spawn(async move {
                    let pair = load_pair_at(&repo, old, new, anyway);
                    let pages = [pdf_page(&pair.old), pdf_page(&pair.new)];
                    (pair, pages)
                })
                .await;
            let (pair, pages) = pair;
            let _ = this.update(cx, |this, cx| {
                if let Some(v) = this.file_view_mut(&target) {
                    let [po, pn] = pages;
                    let mut images = [picture(&pair.old), picture(&pair.new)];
                    for (ix, page) in [po, pn].into_iter().enumerate() {
                        if let Some(p) = page {
                            v.page_dims[ix] = Some((p.width, p.height));
                            images[ix] = Some(Arc::new(gpui_kit::Image::from_bytes(
                                gpui_kit::ImageFormat::Bmp,
                                p.bmp,
                            )));
                        }
                    }
                    v.images = images;
                    v.pair = Some(pair);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Turns the rendered view of Markdown, CSV and JSON on or off (kept across files).
    pub(super) fn toggle_rendered(&mut self, cx: &mut Context<Self>) {
        self.diff_rendered = !self.diff_rendered;
        self.load_rendered(cx);
        cx.notify();
    }

    /// Reads and renders the open file's newer version, when the rendered view is on and the
    /// file is a kind that has one.
    pub(super) fn load_rendered(&mut self, cx: &mut Context<Self>) {
        use crate::app::file_preview::text::{render, text_kind};
        self.diff_render = None;
        let (Some(src), Some(state)) = (self.diff_open.clone(), self.repo.as_ref()) else {
            return;
        };
        let Some(kind) = text_kind(src.path()).filter(|_| self.diff_rendered) else {
            return;
        };
        let repo = state.repo.clone();
        self.diff_render = Some((src.clone(), None));
        cx.spawn(async move |this, cx| {
            let wanted = src.clone();
            let rendered = cx
                .background_spawn(async move {
                    let pair = crate::app::file_preview::load::load_pair(&repo, &src, false);
                    let side = pair.new.or(pair.old)?.ok()?;
                    let text = side
                        .blob
                        .complete
                        .then(|| String::from_utf8(side.blob.bytes).ok())
                        .flatten()?;
                    Some(render(kind, &text))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some((s, r)) = this.diff_render.as_mut()
                    && *s == wanted
                {
                    // Unreadable or too large: say so rather than hide the diff silently.
                    *r =
                        Some(rendered.unwrap_or(crate::app::file_preview::text::Rendered::Invalid));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The rendered file in place of the diff rows, while the rendered view is on.
    pub(super) fn render_rendered(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::app::file_preview::text::Rendered;
        use crate::forge::github::text::Line;
        let (src, rendered) = self.diff_render.as_ref()?;
        if self.diff_open.as_ref() != Some(src) {
            return None;
        }
        let theme = cx.theme().clone();
        let Some(rendered) = rendered else {
            return Some(crate::ui::pattern::loading(s::LOADING, cx).into_any_element());
        };
        let mut body = div().flex().flex_col().min_w_0().p_3().gap_1();
        match rendered {
            Rendered::Markdown(lines) => {
                for line in lines {
                    body = body.child(match line {
                        Line::Heading(t) => div()
                            .pt_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t.clone()),
                        Line::Bullet(t) => div()
                            .flex()
                            .gap_1()
                            .child(div().flex_none().child("•"))
                            .child(div().min_w_0().child(t.clone())),
                        Line::Code(t) => div()
                            .px_2()
                            .bg(theme.muted)
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .whitespace_nowrap()
                            .child(t.clone()),
                        Line::Text(t) => div().min_w_0().child(t.clone()),
                        Line::Blank => div().h_2(),
                    });
                }
            }
            Rendered::Json(text) => {
                body = body.child(
                    div()
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .whitespace_nowrap()
                        .children(text.lines().map(|l| div().child(l.to_string()))),
                );
            }
            Rendered::Table(t) => {
                let mut grid = div()
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(theme.border);
                for (r, row) in t.rows.iter().enumerate() {
                    let mut line = div()
                        .flex()
                        .when(r > 0, |d| d.border_t_1().border_color(theme.border));
                    if r == 0 {
                        line = line.font_weight(FontWeight::SEMIBOLD).bg(theme.muted);
                    }
                    for c in row {
                        line = line.child(
                            div()
                                .w(px(140.))
                                .flex_none()
                                .px_2()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .border_r_1()
                                .border_color(theme.border)
                                .child(c.replace('\n', " ")),
                        );
                    }
                    grid = grid.child(line);
                }
                body = body.child(grid);
                if t.cut_short {
                    body = body.child(
                        div()
                            .pt_1()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(s::FP_TABLE_CUT),
                    );
                }
            }
            Rendered::Invalid => {
                body = body.child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child(s::FP_RENDER_INVALID),
                );
            }
        }
        Some(
            div()
                .id("fp-rendered")
                .size_full()
                .overflow_scroll()
                .child(body)
                .into_any_element(),
        )
    }

    /// The preview for a binary file, in place of the diff text.
    pub(super) fn render_file_view(&self, view: &FileView, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(pair) = view.pair.as_ref() else {
            return div()
                .p_3()
                .child(crate::ui::pattern::loading(s::LOADING, cx))
                .into_any_element();
        };
        let line = |ix: usize, label: &'static str, side: &Option<Result<Loaded, ReadError>>| {
            let text = match side {
                None => s::FP_NONE.to_string(),
                Some(Ok(l)) => side_line(&l.side),
                Some(Err(e)) => read_error(e),
            };
            div()
                .flex()
                .gap_2()
                .min_w_0()
                .child(
                    div()
                        .flex_none()
                        .w(px(56.))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
                .child(
                    crate::ui::labels::clip(view.target.id(&format!("line-{ix}")), text).flex_1(),
                )
        };
        let too_large = [&pair.old, &pair.new]
            .iter()
            .filter_map(|s| s.as_ref()?.as_ref().ok())
            .find(|l| needs_whole(&l.side))
            .map(|l| l.side.size);
        let mut col = div()
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .border_b_1()
            .border_color(theme.border)
            .child(line(0, view.target.labels().0, &pair.old))
            .child(line(1, view.target.labels().1, &pair.new));
        if let Some(size) = too_large {
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pt_1()
                    .child(div().text_color(theme.muted_foreground).child(format!(
                        "{} ({})",
                        s::FP_TOO_LARGE,
                        human_size(size)
                    )))
                    .child(
                        crate::ui::button::secondary(
                            view.target.id("anyway"),
                            crate::ui::button::Size::Small,
                        )
                        .label(s::FP_PREVIEW_ANYWAY)
                        .tooltip(s::FP_PREVIEW_ANYWAY_TIP)
                        .on_click({
                            let target = view.target.clone();
                            let binary = view.binary;
                            cx.listener(move |this, _, _, cx| {
                                this.load_file_view(target.clone(), true, binary, cx);
                                cx.notify();
                            })
                        }),
                    ),
            );
        }
        if let Some(images) = self.render_images(view, pair, cx) {
            col = col.child(images);
        }
        if let Some(list) = render_archive(&view.target, pair, cx) {
            col = col.child(list);
        }
        if let Some(v) = view.video.as_ref() {
            col = col.child(self.render_video(&view.target, v, cx));
        }
        let mut play = div().flex().flex_wrap().gap_2().pt_1();
        let mut any = false;
        for (ix, side) in [&pair.old, &pair.new].into_iter().enumerate() {
            if side
                .as_ref()
                .and_then(|s| s.as_ref().ok())
                .is_some_and(|l| l.side.kind.is_video())
            {
                any = true;
                let label = if ix == 0 {
                    view.target.labels().0
                } else {
                    view.target.labels().1
                };
                let (t1, t2) = (view.target.clone(), view.target.clone());
                let showing = view.video.as_ref().is_some_and(|v| v.side == ix);
                play = play
                    .when(!showing, |d| {
                        d.child(crate::ui::toolbar::pointer(
                            crate::ui::button::primary(
                                view.target.id(&format!("play-here-{ix}")),
                                crate::ui::button::Size::Small,
                            )
                            .icon(crate::ui::icons::PLAY)
                            .label(format!("{} ({label})", s::FP_PLAY))
                            .tooltip(s::FP_PLAY_TIP)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.play_video(&t1, ix, cx)),
                            ),
                            true,
                        ))
                    })
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary(
                            view.target.id(&format!("play-{ix}")),
                            crate::ui::button::Size::Small,
                        )
                        .label(format!("{} ({label})", s::FP_OPEN_PLAYER))
                        .tooltip(s::FP_OPEN_PLAYER_TIP)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_in_player(&t2, ix, cx)),
                        ),
                        true,
                    ));
            }
        }
        if any {
            col = col.child(play);
        }
        col.into_any_element()
    }

    /// Plays one side of a video inside the preview: the work-tree file where it is, or a
    /// stored version copied into the cache folder first (off the UI thread).
    pub(super) fn play_video(&mut self, target: &Target, ix: usize, cx: &mut Context<Self>) {
        let (Some(state), Some(cache)) = (self.repo.as_ref(), crate::app::settings::cache_dir())
        else {
            return;
        };
        let repo = state.repo.clone();
        let (old, new) = target_sides(target);
        let Some((source, path)) = (if ix == 0 { old } else { new }) else {
            return;
        };
        let dir = cache.join("file-preview");
        let target = target.clone();
        let start = cx.spawn({
            let target = target.clone();
            async move |this, cx| {
                let file = cx
                    .background_spawn(async move {
                        crate::app::file_preview::player::file_for(&repo, &source, &path, &dir)
                    })
                    .await;
                let started = this.update(cx, |this, cx| {
                    let Some(v) = this
                        .file_view_mut(&target)
                        .and_then(|f| f.video.as_mut())
                        .filter(|v| v.side == ix)
                    else {
                        return false;
                    };
                    match file {
                        Ok(f) => {
                            v.player = Some(Player::start(f, true));
                            true
                        }
                        Err(e) => {
                            v.status.error = Some(read_error(&e));
                            cx.notify();
                            false
                        }
                    }
                });
                if started.unwrap_or(false) {
                    let _ = this.update(cx, |_, cx| cx.notify());
                }
            }
        });
        if let Some(fv) = self.file_view_mut(&target) {
            let gone = fv.video.take().and_then(|v| v.picture);
            fv.video = Some(VideoView {
                side: ix,
                player: None,
                picture: None,
                seen: 0,
                status: Status::default(),
                bar: Rc::new(Cell::new(Bounds::default())),
                redraw_until: None,
                _start: start,
            });
            if let Some(p) = gone {
                cx.drop_image(p, None);
            }
            cx.notify();
        }
    }

    /// Takes the newest picture and status from any video playing in this tab; called on
    /// every frame. `true` while one is still starting or playing, so the caller asks for the
    /// next frame: gpui's own frame loop paces the video, not a timer (a timer's wakeup can
    /// wait for the next window event on Windows, `issues/gpui-windows-foreground-wake.md`).
    pub(super) fn poll_videos(&mut self, cx: &mut Context<Self>) -> bool {
        let mut views: Vec<&mut FileView> = Vec::new();
        if let Some(worktrees::DiffExtra::File(v)) = self.diff_extra.as_mut() {
            views.push(v.as_mut());
        }
        if let Some(v) = self.conflict.as_mut().and_then(|c| c.preview.as_mut()) {
            views.push(v);
        }
        let mut live = false;
        let mut gone = Vec::new();
        for fv in views {
            let Some(v) = fv.video.as_mut() else {
                continue;
            };
            let Some(player) = v.player.as_ref() else {
                live |= v.status.error.is_none();
                continue;
            };
            if let Some((n, f)) = player.frame_after(v.seen) {
                v.seen = n;
                v.redraw_until = None;
                if let Some(img) = render_image(&f) {
                    gone.extend(v.picture.replace(img));
                }
            }
            v.status = player.status();
            // Keep drawing until the first picture is in and while it plays.
            live |= v.status.error.is_none() && (v.status.playing || v.picture.is_none());
            live |= v
                .redraw_until
                .is_some_and(|t| std::time::Instant::now() < t);
        }
        for p in gone {
            // The old picture leaves the window's texture store, or each frame would stay.
            cx.drop_image(p, None);
        }
        live
    }

    /// Sends `command` to the video playing at `target`.
    fn video_command(&mut self, target: &Target, command: Command, cx: &mut Context<Self>) {
        if let Some(v) = self.file_view_mut(target).and_then(|f| f.video.as_mut())
            && let Some(p) = v.player.as_ref()
        {
            p.send(command);
            // The player's thread answers within a frame or two; half a second covers a slow
            // seek without drawing forever when a command changes no picture (mute).
            v.redraw_until =
                Some(std::time::Instant::now() + std::time::Duration::from_millis(500));
            cx.notify();
        }
    }

    /// Stops the video playing at `target` and removes it from the preview.
    fn close_video(&mut self, target: &Target, cx: &mut Context<Self>) {
        let gone = self
            .file_view_mut(target)
            .and_then(|f| f.video.take())
            .and_then(|v| v.picture);
        if let Some(p) = gone {
            cx.drop_image(p, None);
        }
        cx.notify();
    }

    /// The playing video: its picture, then play or pause, five seconds back and forward, the
    /// time, a progress bar a click jumps along, mute, and close.
    fn render_video(&self, target: &Target, v: &VideoView, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        const MAX_W: f32 = 640.;
        const MAX_H: f32 = 420.;
        let st = &v.status;
        if let Some(e) = &st.error {
            return crate::ui::pattern::error(e.clone(), cx).into_any_element();
        }
        let picture = match &v.picture {
            Some(p) => {
                let size = p.size(0);
                let (w, h) = fit(size.width.0 as u32, size.height.0 as u32, MAX_W, MAX_H);
                img(ImageSource::Render(p.clone()))
                    .w(px(w))
                    .h(px(h))
                    .into_any_element()
            }
            None => crate::ui::pattern::loading(s::FP_VIDEO_STARTING, cx).into_any_element(),
        };
        let step = |by: f32| -> Command {
            let d = st.duration.map_or(0., |d| d.as_secs_f32()).max(0.001);
            Command::Seek((st.position.as_secs_f32() + by) / d)
        };
        let button =
            |id: &str, icon, tip: &'static str, command: Command, cx: &mut Context<Self>| {
                let t = target.clone();
                crate::ui::toolbar::pointer(
                    crate::ui::button::ghost(target.id(id), crate::ui::button::Size::Small)
                        .icon(icon)
                        .tooltip(tip)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.video_command(&t, command, cx)),
                        ),
                    true,
                )
            };
        let (play_icon, play_tip, play_cmd) = if st.playing {
            (crate::ui::icons::PAUSE, s::FP_PAUSE, Command::Pause)
        } else {
            (crate::ui::icons::PLAY, s::FP_PLAY, Command::Play)
        };
        let (mute_icon, mute_tip) = if st.muted {
            (crate::ui::icons::SOUND_OFF, s::FP_UNMUTE)
        } else {
            (crate::ui::icons::SOUND_ON, s::FP_MUTE)
        };
        let done = playback::progress(st);
        let bar = v.bar.clone();
        let seek_target = target.clone();
        let close_target = target.clone();
        let time = format!(
            "{} / {}",
            playback::clock(st.position),
            st.duration.map_or_else(|| "–".to_string(), playback::clock)
        );
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .child(picture)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w(px(MAX_W))
                    .child(button("v-play", play_icon, play_tip, play_cmd, cx))
                    .child(button(
                        "v-back",
                        crate::ui::icons::REWIND,
                        s::FP_BACK_5,
                        step(-5.),
                        cx,
                    ))
                    .child(button(
                        "v-fwd",
                        crate::ui::icons::FAST_FORWARD,
                        s::FP_FORWARD_5,
                        step(5.),
                        cx,
                    ))
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(time),
                    )
                    .child(
                        div()
                            .id(target.id("v-bar"))
                            .relative()
                            .flex_1()
                            .h(px(crate::ui::layout::PROGRESS_BAR))
                            .rounded_full()
                            .bg(theme.border)
                            .cursor_pointer()
                            .tooltip(crate::ui::menus::tip(s::FP_SEEK_TIP))
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .h_full()
                                    .rounded_full()
                                    .bg(theme.primary)
                                    .w(relative(done)),
                            )
                            .child(
                                canvas(move |bounds, _, _| bar.set(bounds), |_, _, _, _| {})
                                    .absolute()
                                    .size_full(),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                    let at = this
                                        .file_view_mut(&seek_target)
                                        .and_then(|f| f.video.as_ref())
                                        .map(|v| v.bar.get());
                                    if let Some(b) = at.filter(|b| b.size.width > px(0.)) {
                                        let x = (e.position.x - b.origin.x) / b.size.width;
                                        this.video_command(&seek_target, Command::Seek(x), cx);
                                    }
                                }),
                            ),
                    )
                    .child(button(
                        "v-mute",
                        mute_icon,
                        mute_tip,
                        Command::Mute(!st.muted),
                        cx,
                    ))
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::ghost(
                            target.id("v-close"),
                            crate::ui::button::Size::Small,
                        )
                        .icon(crate::ui::icons::CLOSE)
                        .tooltip(s::FP_CLOSE_VIDEO)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.close_video(&close_target, cx)),
                        ),
                        true,
                    )),
            )
            .into_any_element()
    }

    /// Hands one side of a video to the system's default player: the work-tree file as it is,
    /// or a stored version copied into the cache folder first (off the UI thread).
    pub(super) fn open_in_player(&mut self, target: &Target, ix: usize, cx: &mut Context<Self>) {
        let (Some(state), Some(cache)) = (self.repo.as_ref(), crate::app::settings::cache_dir())
        else {
            return;
        };
        let repo = state.repo.clone();
        let (old, new) = target_sides(target);
        let Some((source, path)) = (if ix == 0 { old } else { new }) else {
            return;
        };
        let dir = cache.join("file-preview");
        cx.spawn(async move |this, cx| {
            let file = cx
                .background_spawn(async move {
                    crate::app::file_preview::player::file_for(&repo, &source, &path, &dir)
                })
                .await;
            let _ = this.update(cx, |this, cx| match file {
                Ok(f) => cx.open_with_system(&f),
                Err(e) => {
                    this.op_error = Some(read_error(&e));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Old and new pictures of an image: side by side, swiped or as an onion skin.
    fn render_images(
        &self,
        view: &FileView,
        pair: &Pair,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let [old, new] = &view.images;
        if old.is_none() && new.is_none() {
            return None;
        }
        const MAX_W: f32 = 640.;
        const MAX_H: f32 = 420.;
        let mut col = div().flex().flex_col().gap_2().pt_2();
        let both = old.is_some() && new.is_some();
        if both {
            let mode_button = |id: &'static str, m: Compare, label: &'static str| {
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
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(mode_button(
                        "fp-side",
                        Compare::SideBySide,
                        s::FP_SIDE_BY_SIDE,
                    ))
                    .child(mode_button("swipe", Compare::Swipe, s::FP_SWIPE))
                    .child(mode_button("onion", Compare::Onion, s::FP_ONION)),
            );
        }
        let picture = |image: &Arc<gpui_kit::Image>, w: f32, h: f32| {
            img(image.clone())
                .w(px(w))
                .h(px(h))
                .flex_none()
                .object_fit(ObjectFit::Contain)
        };
        let mode = if both { view.mode } else { Compare::SideBySide };
        match mode {
            Compare::SideBySide => {
                let one = |label: &'static str,
                           image: &Option<Arc<gpui_kit::Image>>,
                           d: Option<(u32, u32)>| {
                    let body = match (image, d) {
                        (Some(i), Some((w, h))) => {
                            let (w, h) = fit(w, h, MAX_W / 2., MAX_H);
                            picture(i, w, h).into_any_element()
                        }
                        (Some(i), None) => img(i.clone())
                            .max_w_full()
                            .max_h(px(MAX_H))
                            .object_fit(ObjectFit::Contain)
                            .into_any_element(),
                        (None, _) => div()
                            .text_color(theme.muted_foreground)
                            .child(s::FP_NONE)
                            .into_any_element(),
                    };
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
                                .child(label),
                        )
                        .child(body)
                };
                col = col.child(
                    div()
                        .flex()
                        .gap_3()
                        .child(one(
                            view.target.labels().0,
                            old,
                            dims(&pair.old).or(view.page_dims[0]),
                        ))
                        .child(one(
                            view.target.labels().1,
                            new,
                            dims(&pair.new).or(view.page_dims[1]),
                        )),
                );
            }
            Compare::Swipe | Compare::Onion => {
                let (Some(o), Some(n)) = (old, new) else {
                    return None;
                };
                let (w, h) = dims(&pair.new)
                    .or(view.page_dims[1])
                    .or(dims(&pair.old))
                    .or(view.page_dims[0])
                    .map_or((MAX_W, MAX_H), |(w, h)| fit(w, h, MAX_W, MAX_H));
                let v = view.slider.read(cx).value().start() / 100.;
                // Each version is fitted to the stage by its own shape and centred in a clipped
                // box the stage's size: an `img` given the stage's box grows to its own aspect
                // ratio (a 160x120 picture on a 200x120 stage drew taller than the stage).
                let sized = |image: &Arc<gpui_kit::Image>, d: Option<(u32, u32)>| {
                    let (iw, ih) = d.map_or((w, h), |(a, b)| fit(a, b, w, h));
                    div()
                        .w(px(w))
                        .h(px(h))
                        .flex()
                        .items_center()
                        .justify_center()
                        .overflow_hidden()
                        .child(picture(image, iw, ih))
                };
                let o_dims = dims(&pair.old).or(view.page_dims[0]);
                let n_dims = dims(&pair.new).or(view.page_dims[1]);
                let mut stage = div()
                    .relative()
                    .w(px(w))
                    .h(px(h))
                    .flex_none()
                    .bg(theme.muted)
                    .overflow_hidden()
                    .child(div().absolute().top_0().left_0().child(sized(o, o_dims)));
                stage = if mode == Compare::Swipe {
                    stage
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .w(px(w * v))
                                .h(px(h))
                                .overflow_hidden()
                                .child(div().absolute().top_0().left_0().child(sized(n, n_dims))),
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
                            .child(sized(n, n_dims)),
                    )
                };
                let (before, after) = view.target.labels();
                let (left, right) = if mode == Compare::Swipe {
                    (after, before)
                } else {
                    (before, after)
                };
                let label = |t: &'static str| {
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(t)
                };
                col = col.child(stage).child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w(px(w.max(200.)))
                        .child(label(left))
                        .child(div().flex_1().child(
                            Slider::new(&view.slider).horizontal().accessibility_label(
                                if mode == Compare::Swipe {
                                    s::FP_SWIPE
                                } else {
                                    s::FP_ONION
                                },
                            ),
                        ))
                        .child(label(right)),
                );
            }
        }
        Some(col.into_any_element())
    }
}

/// The most archive rows drawn; the rest are counted.
const ARCHIVE_ROWS: usize = 1000;

/// One row of an archive's list: its status letter ("A", "D", "M", or "" when only one version
/// is listed), its path and its size (or "old → new").
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ArchiveRow {
    pub(super) letter: &'static str,
    pub(super) path: String,
    pub(super) size: String,
}

fn listing(
    side: &Option<Result<Loaded, ReadError>>,
) -> Option<&crate::app::file_preview::archive::Listing> {
    match &side.as_ref()?.as_ref().ok()?.side.detail {
        Detail::Archive(Ok(l)) => Some(l),
        _ => None,
    }
}

/// The rows for an archive change: what changed between two listed versions, or every entry
/// of the one version there is. `None` when neither side is a listed archive. Pure.
pub(super) fn archive_rows(pair: &Pair) -> Option<(Vec<ArchiveRow>, bool)> {
    use crate::app::file_preview::archive::{Change, diff_entries};
    match (listing(&pair.old), listing(&pair.new)) {
        (Some(o), Some(n)) => {
            let rows = diff_entries(&o.entries, &n.entries)
                .into_iter()
                .map(|c| ArchiveRow {
                    letter: match c.change {
                        Change::Added => "A",
                        Change::Removed => "D",
                        Change::Modified => "M",
                    },
                    size: match (c.old_size, c.new_size) {
                        (Some(a), Some(b)) => format!("{} → {}", human_size(a), human_size(b)),
                        (a, b) => human_size(a.or(b).unwrap_or(0)),
                    },
                    path: c.path,
                })
                .collect();
            Some((rows, o.cut_short || n.cut_short))
        }
        (Some(l), None) | (None, Some(l)) => Some((
            l.entries
                .iter()
                .map(|e| ArchiveRow {
                    letter: "",
                    path: e.path.clone(),
                    size: human_size(e.size),
                })
                .collect(),
            l.cut_short,
        )),
        (None, None) => None,
    }
}

/// An archive's list of changed (or all) entries.
fn render_archive(target: &Target, pair: &Pair, cx: &mut Context<Tab>) -> Option<AnyElement> {
    let theme = cx.theme().clone();
    let (rows, cut_short) = archive_rows(pair)?;
    let mut list = div()
        .id(target.id("archive"))
        .flex()
        .flex_col()
        .pt_2()
        .max_h(px(360.))
        .overflow_y_scroll();
    if rows.is_empty() {
        list = list.child(
            div()
                .text_color(theme.muted_foreground)
                .child(s::FP_ARCHIVE_SAME),
        );
    }
    for (i, r) in rows.iter().take(ARCHIVE_ROWS).enumerate() {
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(crate::ui::status::mark(r.letter, &theme))
                .child(clip(target.id(&format!("entry-{i}")), r.path.clone()).flex_1())
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(r.size.clone()),
                ),
        );
    }
    let more = rows.len().saturating_sub(ARCHIVE_ROWS);
    if more > 0 || cut_short {
        list = list.child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(s::fp_more_entries(more)),
        );
    }
    Some(list.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::{archive_rows, duration, needs_whole, side_line, wants_preview};
    use crate::app::file_preview::archive::fixtures::zip;
    use crate::app::file_preview::load::{Loaded, Pair};
    use crate::git::blob::Blob;

    #[test]
    fn summary_lines_and_the_cap() {
        let side = crate::app::file_preview::summarize(
            "a.bin",
            &Blob {
                size: 2048,
                bytes: vec![0; 16],
                complete: false,
            },
        );
        assert_eq!(side_line(&side), "Binary file, 2.0 KB");
        assert!(!needs_whole(&side), "a summary never needs the whole file");
        let png = crate::app::file_preview::summarize(
            "a.png",
            &Blob {
                size: 20_000_000,
                bytes: b"\x89PNG\r\n\x1a\n".to_vec(),
                complete: false,
            },
        );
        assert!(needs_whole(&png));
        assert!(wants_preview("a.png", false));
        assert!(wants_preview("a.dat", true));
        assert!(!wants_preview("a.rs", false));
    }

    fn loaded(path: &str, bytes: Vec<u8>) -> Loaded {
        let blob = Blob {
            size: bytes.len() as u64,
            bytes,
            complete: true,
        };
        Loaded {
            side: crate::app::file_preview::summarize(path, &blob),
            blob,
        }
    }

    #[test]
    fn video_lines_and_lengths() {
        assert_eq!(duration(42_500), "0:42");
        assert_eq!(duration(3_725_000), "1:02:05");
        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&65_000u32.to_be_bytes());
        let b = |kind: &[u8], body: &[u8]| {
            let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
            v.extend_from_slice(kind);
            v.extend_from_slice(body);
            v
        };
        let file = [b(b"ftyp", b"isom"), b(b"moov", &b(b"mvhd", &mvhd))].concat();
        let side = loaded("clip.mp4", file).side;
        assert_eq!(side_line(&side), "MP4 video, 128 B, 1:05");
        let pdf = loaded(
            "r.pdf",
            crate::app::file_preview::pdf::fixtures::pdf(3, "Plan"),
        );
        assert!(
            side_line(&pdf.side).ends_with(", 3 pages, “Plan”"),
            "{}",
            side_line(&pdf.side)
        );
    }

    #[test]
    fn archive_rows_show_changes_or_every_entry() {
        let old = loaded(
            "r.docx",
            zip(&[("word/document.xml", b"hello"), ("a", b"1")]),
        );
        let new = loaded(
            "r.docx",
            zip(&[
                ("word/document.xml", b"hello world"),
                ("a", b"1"),
                ("img.png", b"x"),
            ]),
        );
        assert_eq!(side_line(&new.side), "ZIP archive, 313 B, 3 files");
        let pair = Pair {
            old: Some(Ok(old.clone())),
            new: Some(Ok(new)),
        };
        let (rows, cut) = archive_rows(&pair).unwrap();
        assert!(!cut);
        assert_eq!(
            rows.iter()
                .map(|r| (r.letter, r.path.as_str()))
                .collect::<Vec<_>>(),
            [("A", "img.png"), ("M", "word/document.xml")]
        );
        assert_eq!(rows[1].size, "5 B → 11 B");
        let one = Pair {
            old: None,
            new: Some(Ok(old)),
        };
        assert_eq!(archive_rows(&one).unwrap().0.len(), 2);
        assert!(archive_rows(&Pair::default()).is_none());
    }
}
