//! File previews in the diff panel (plan `file-preview`): a binary change shows what each side
//! is (kind, size, and whatever its summary learned) instead of "no changes". Both sides are
//! read and summarised off the UI thread (`app::file_preview::load::load_pair`); a newer
//! selection drops an older read's answer.

use super::*;
use crate::app::file_preview::load::{Loaded, Pair, ReadError};
use crate::app::file_preview::{Detail, Kind, Side};
use crate::git::lfs::human_size;

/// What the diff panel shows for a previewed file.
pub(super) struct FileView {
    /// Both sides, once read.
    pub(super) pair: Option<Pair>,
    /// git saw the change as binary (no diff text to show under the preview).
    pub(super) binary: bool,
}

/// Whether a file at `path` gets the preview: a binary change, or a kind it draws whatever git
/// thinks of its bytes. Pure.
pub(super) fn wants_preview(path: &str, binary: bool) -> bool {
    binary || crate::app::file_preview::kind::by_extension(path).is_some()
}

/// One side's summary in plain words: "PNG image, 12.0 KB". Pure.
pub(super) fn side_line(side: &Side) -> String {
    let mut parts = vec![s::fp_kind(side.kind), human_size(side.size)];
    if let Detail::Lfs { size, .. } = &side.detail {
        parts.push(format!("{} {}", s::FP_LFS_OBJECT, human_size(*size)));
    }
    parts.join(", ")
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
    /// Reads both sides of `source` for the preview, past the cap when `anyway`.
    pub(super) fn load_file_view(
        &mut self,
        source: &PatchSource,
        anyway: bool,
        binary: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        self.diff_extra = Some(worktrees::DiffExtra::File(FileView { pair: None, binary }));
        let wanted = source.clone();
        let src = source.clone();
        cx.spawn(async move |this, cx| {
            let pair = cx
                .background_spawn(async move {
                    crate::app::file_preview::load::load_pair(&repo, &src, anyway)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.diff_open.as_ref() == Some(&wanted)
                    && let Some(worktrees::DiffExtra::File(v)) = this.diff_extra.as_mut()
                {
                    v.pair = Some(pair);
                    cx.notify();
                }
            });
        })
        .detach();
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
                .child(crate::ui::labels::clip(("fp-line", ix), text).flex_1())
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
            .child(line(0, s::IMAGE_BEFORE, &pair.old))
            .child(line(1, s::IMAGE_AFTER, &pair.new));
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
                        crate::ui::button::secondary("fp-anyway", crate::ui::button::Size::Small)
                            .label(s::FP_PREVIEW_ANYWAY)
                            .tooltip(s::FP_PREVIEW_ANYWAY_TIP)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let binary = matches!(
                                    this.diff_extra,
                                    Some(worktrees::DiffExtra::File(FileView { binary: true, .. }))
                                );
                                if let Some(source) = this.diff_open.clone() {
                                    this.load_file_view(&source, true, binary, cx);
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }
        col.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{needs_whole, side_line, wants_preview};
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
}
