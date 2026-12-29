//! The undo timeline panel (N1a): every action on the repository, newest first, from HEAD's
//! reflog, dropped stashes, backups and this tab's command log, each with "Put it back" where
//! git can. Shown at the bottom like the command log; read off the UI thread.

use gpui_kit::component::Disableable as _;

use super::branches::error_text;
use super::*;
use crate::git::timeline::{Moment, PutBack, Source};
use crate::ui::zoom::px;

impl Tab {
    pub(super) fn on_toggle_timeline(
        &mut self,
        _: &ToggleTimeline,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_timeline = !self.show_timeline;
        if self.show_timeline {
            self.load_timeline(cx);
        }
        cx.notify();
    }

    /// Reads the timeline again in the background (after it opens, and after a put back).
    pub(super) fn load_timeline(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        let log = self.log.snapshot();
        cx.spawn(async move |this, cx| {
            let r = async move { repo.timeline(&log).await.map_err(|e| error_text(&e)) }.await;
            let _ = this.update(cx, |this, cx| {
                this.timeline = Some(r);
                cx.notify();
            });
        })
        .detach();
    }

    /// "Put it back", confirmed; HEAD is backed up first when it moves.
    fn put_back(&mut self, p: PutBack, what: String, window: &mut Window, cx: &mut Context<Self>) {
        let desc = match &p {
            PutBack::Reset(id) => format!(
                "{what}\n\n{}",
                crate::msg!("tl-desc-reset-to", commit = short(id))
            ),
            PutBack::Branch { name, id } => {
                format!(
                    "{what}\n\n{}",
                    crate::msg!("tl-desc-branch-at", name, commit = short(id))
                )
            }
            PutBack::File { .. } => format!("{what}\n\n{}", s::TL_DESC_FILE),
            PutBack::Stash { .. } => format!("{what}\n\n{}", s::TL_DESC_STASH),
        };
        self.confirm_as(
            window,
            cx,
            gpui_kit::component::button::ButtonVariant::Primary,
            (s::TL_PUT_BACK_TITLE.get(), s::TL_PUT_BACK.get()),
            desc,
            move |this, w, cx| {
                let p = p.clone();
                this.doing(s::PUTTING_BACK, "");
                this.run_write(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.put_back(&p).await.map_err(|e| error_text(&e))
                    },
                    |this, _, cx| this.load_timeline(cx),
                )
            },
        );
    }

    /// Settings, Advanced, "Clear backups", confirmed: every backup ref of this repository.
    pub(super) fn confirm_clear_backups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm(
            window,
            cx,
            s::BACKUPS_CLEAR_TITLE.get(),
            s::BACKUPS_CLEAR_BODY.into(),
            s::BACKUPS_CLEAR.get(),
            |this, w, cx| {
                this.doing(s::CLEARING_BACKUPS, "");
                this.run_write_with(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.clear_backups().await.map_err(|e| error_text(&e))
                    },
                    |this, n, _, cx| {
                        this.op_notice = Some(crate::msg!("backups-cleared-count", count = n));
                        if this.show_timeline {
                            this.load_timeline(cx);
                        }
                    },
                )
            },
        );
    }

    pub(super) fn render_timeline(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let now = crate::app::time::now();
        let header = div()
            .px_3()
            .py_1()
            .flex()
            .gap_2()
            .items_center()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.muted_foreground)
            .child(s::TL_TITLE)
            .child(
                crate::ui::button::ghost("tl-reload", crate::ui::button::Size::Small)
                    .label(s::REFRESH)
                    .on_click(cx.listener(|this, _, _, cx| this.load_timeline(cx))),
            );
        let body = match &self.timeline {
            None => crate::ui::pattern::loading(s::LOADING, cx).into_any_element(),
            Some(Err(e)) => div()
                .px_3()
                .text_color(theme.danger)
                .child(e.clone())
                .into_any_element(),
            Some(Ok(list)) if list.is_empty() => div()
                .px_3()
                .text_color(theme.muted_foreground)
                .child(s::TL_EMPTY)
                .into_any_element(),
            Some(Ok(list)) => {
                let list = list.clone();
                let mut rows = Vec::new();
                for (i, m) in list.iter().take(500).enumerate() {
                    rows.push(self.timeline_row(i, m, now, &theme, cx));
                }
                div()
                    .id("timeline-list")
                    .flex_1()
                    .overflow_y_scrollbar()
                    .px_3()
                    .text_xs()
                    .children(rows)
                    .into_any_element()
            }
        };
        div()
            .id("timeline")
            .h(px(crate::ui::layout::LOG_HEIGHT))
            .flex_none()
            .border_t_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .child(header)
            .child(body)
    }

    fn timeline_row(
        &self,
        i: usize,
        m: &Moment,
        now: i64,
        theme: &gpui_kit::component::Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let source = match m.source {
            Source::Reflog => s::TL_SRC_REFLOG,
            Source::DroppedStash => s::TL_SRC_STASH,
            Source::Backup => s::TL_SRC_BACKUP,
            Source::App => s::TL_SRC_APP,
        };
        let busy = self.busy;
        div()
            .id(("tl", i))
            .flex()
            .gap_2()
            .items_center()
            .min_h(rems(crate::ui::layout::ROW_BUTTON_H))
            .hover(|s| s.bg(theme.list_hover))
            .child(
                div()
                    .w(px(96.))
                    .flex_none()
                    .text_color(theme.muted_foreground)
                    .child(crate::ui::strings::ago(m.time, now)),
            )
            .child(
                div()
                    .w(px(64.))
                    .flex_none()
                    .text_color(theme.muted_foreground)
                    .child(source),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .when(m.source == Source::App, |d| {
                        d.font_family(theme.mono_font_family.clone())
                    })
                    .child(m.what.clone()),
            )
            .when_some(m.put_back.clone(), |d, p| {
                let what = m.what.clone();
                d.child(
                    crate::ui::button::in_row(crate::ui::button::secondary(
                        ("tl-put", i),
                        crate::ui::button::Size::Small,
                    ))
                    .label(s::TL_PUT_BACK)
                    .tooltip(s::TL_PUT_BACK_TIP)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.put_back(p.clone(), what.clone(), w, cx)
                    })),
                )
            })
            .into_any_element()
    }
}

fn short(id: &str) -> &str {
    &id[..id.len().min(8)]
}
