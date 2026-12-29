//! File previews in the diff panel (plan `file-preview`): a binary change shows what each side
//! is (kind, size, and whatever its summary learned) instead of "no changes". Both sides are
//! read and summarised off the UI thread (`app::file_preview::load::load_pair`); a newer
//! selection drops an older read's answer.

use super::*;
use crate::app::file_preview::load::{Loaded, Pair, ReadError};
use crate::app::file_preview::playback::{self, Command, Player, Status};
use crate::app::file_preview::{Detail, Kind, Side};
use crate::git::lfs::human_size;
use crate::ui::zoom::px;
use gpui_kit::component::slider::{Slider, SliderState};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

pub(super) mod pictures;
mod video;
use pictures::Pictures;
use video::VideoView;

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
            Target::Diff(_) => (s::IMAGE_BEFORE.get(), s::IMAGE_AFTER.get()),
            Target::Conflict(_) => (s::OURS.get(), s::THEIRS.get()),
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
    pub(super) pair: Option<Arc<Pair>>,
    /// git saw the change as binary (no diff text to show under the preview).
    pub(super) binary: bool,
    /// Each side drawn: an image, a font's sample or a PDF's pages. Freed with this view.
    pub(super) pictures: Entity<Pictures>,
    /// The page the user picked in the strip, kept when the file is read again.
    pub(super) page: Option<usize>,
    pub(super) mode: Compare,
    /// The swipe divider's place, or the onion skin's amount, 0 to 100.
    pub(super) slider: Entity<SliderState>,
    _slider_sub: Subscription,
    /// A video side playing inside the preview.
    video: Option<VideoView>,
}

/// The size to draw an image of `w` by `h` within `max_w` by `max_h`: shrunk to fit, and small
/// icons enlarged up to four times so they can be seen. Pure.
pub(super) fn fit(w: u32, h: u32, max_w: f32, max_h: f32) -> (f32, f32) {
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    let scale = (max_w / w).min(max_h / h).min(4.);
    (w * scale, h * scale)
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
            parts.push(crate::msg!("fp-lfs-object-size", size = human_size(*size)))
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
        Detail::Font(f) => parts.extend(s::fp_font(f)),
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
    !side.complete
        && (side.kind.is_image()
            || side.kind.is_archive()
            || side.kind.is_font()
            || side.kind == Kind::Pdf)
}

fn read_error(e: &ReadError) -> String {
    match e {
        ReadError::Git(e) => crate::msg!("fp-read-failed-e", e),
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
        let (mode, page) = self
            .file_view_mut(&target)
            .map_or((Compare::SideBySide, None), |v| (v.mode, v.page));
        let slider = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(1.)
                .default_value(50.)
        });
        let sub = cx.observe(&slider, |_, _, cx| cx.notify());
        let pictures = Pictures::new(cx);
        let view = FileView {
            target: target.clone(),
            pair: None,
            binary,
            pictures: pictures.clone(),
            page,
            mode,
            slider,
            _slider_sub: sub,
            video: None,
        };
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
            let pair = Arc::new(load_pair_at(&repo, old, new, anyway).await);
            let shown = pair.clone();
            let Ok(Some(svg)) = this.update(cx, |this, cx| {
                // Another file, or a newer read of this one: this one's pictures are not wanted.
                let v = this
                    .file_view_mut(&target)
                    .filter(|v| v.pictures == pictures)?;
                v.pair = Some(shown);
                cx.notify();
                Some(cx.svg_renderer())
            }) else {
                return;
            };
            // Drawing pages and decoding pictures is real work: the background pool.
            let drawn = cx
                .background_spawn(async move { pictures::draw(&pair, svg) })
                .await;
            pictures.update(cx, |p, cx| p.fill(drawn, cx));
            let _ = this.update(cx, |_, cx| cx.notify());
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
            let pair = crate::app::file_preview::load::load_pair(&repo, &src, false).await;
            // Rendering the text (markup, highlighting) is CPU work: the background pool.
            let rendered = cx
                .background_spawn(async move {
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
            Rendered::Markdown(text) => {
                // Images are refused: a README's picture links would otherwise be fetched,
                // and the app's only network of its own is author pictures.
                body = body.child(crate::ui::markdown::view("fp-markdown", text, None));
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
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(crate::msg!("fp-too-large-size", size = human_size(size))),
                    )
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
        if let Some(pictures) = self.render_pictures(view, pair, cx) {
            col = col.child(pictures);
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
                            .label(crate::msg!("fp-play-label", label))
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
                        .label(crate::msg!("fp-open-player-label", label))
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
mod tests;
