//! The bell (N3b): notifications found by comparing reads of the open change requests (a review
//! asked of you, a failed check on yours, yours merged), and optional OS notifications. The
//! finding is pure (`app::notify`); the reads are the provider reads the window already makes.

use gpui_kit::component::WindowExt as _;

use super::*;
use crate::app::notify::{self, Notice, NoticeKind};
use crate::ui::button::{self, Size};

fn words(n: &Notice) -> String {
    let what = match n.kind {
        NoticeKind::ReviewRequested => s::NOTE_REVIEW_REQUESTED,
        NoticeKind::CheckFailed => s::NOTE_CHECK_FAILED,
        NoticeKind::Merged => s::NOTE_MERGED,
    };
    format!("{what}: #{} {}", n.number, n.title)
}

impl Tab {
    /// New notifications were found: the bell counts them, and the system shows them when the
    /// setting is on.
    pub(super) fn announce(&mut self, fresh: Vec<Notice>, cx: &mut Context<Self>) {
        if fresh.is_empty() || !self.settings.os_notifications {
            return;
        }
        let Some(dir) = self.repo.as_ref().map(|s| s.repo.root.clone()) else {
            return;
        };
        let log = self.log.clone();
        cx.spawn(async move |_, _| {
            for n in fresh {
                notify::show_os(&dir, &log, s::NOTE_APP.get(), &words(&n)).await;
            }
        })
        .detach();
    }

    /// The bell in the toolbar, with the unread count; hidden for plain git.
    pub(super) fn render_bell(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let st = self.repo.as_ref()?;
        if !self.forge_capabilities().change_requests {
            return None;
        }
        let unread = notify::unread(&st.github.notices);
        let label = if unread == 0 {
            s::TB_NOTES.to_string()
        } else {
            crate::msg!("tb-notes-unread", unread)
        };
        Some(
            self.tool("notices", crate::ui::icons::NOTICES, label)
                .tooltip(s::CMD_NOTICES)
                .on_click(cx.listener(|this, _, w, cx| this.open_notices(w, cx)))
                .into_any_element(),
        )
    }

    /// The bell's list: newest first, a click opens the pull request; opening it marks them read.
    pub(super) fn open_notices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(st) = self.repo.as_mut() else {
            return;
        };
        let list = st.github.notices.clone();
        for n in &mut st.github.notices {
            n.read = true;
        }
        cx.notify();
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let mut body = div().flex().flex_col().gap_1().text_sm();
            if list.is_empty() {
                body = body.child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child(s::NOTES_NONE),
                );
            }
            for (i, n) in list.iter().enumerate() {
                let number = n.number;
                let weak = weak.clone();
                body = body.child(
                    div()
                        .id(("notice", i))
                        .flex()
                        .gap_2()
                        .radius_row()
                        .cursor_pointer()
                        .hover(|d| d.bg(theme.list_hover))
                        .when(!n.read, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(clip(("notice-text", i), words(n)).flex_1())
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = weak.update(cx, |t, cx| t.open_pr(number, cx));
                        }),
                );
            }
            let clear = weak.clone();
            dialog.title(s::NOTES_TITLE).child(body).footer(
                crate::ui::pattern::dialog_footer()
                    .child(
                        button::secondary("notices-clear", Size::Regular)
                            .label(s::NOTES_CLEAR)
                            .on_click(move |_, w, cx| {
                                w.close_dialog(cx);
                                let _ = clear.update(cx, |t, cx| {
                                    if let Some(st) = t.repo.as_mut() {
                                        st.github.notices.clear();
                                    }
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        button::primary("notices-close", Size::Regular)
                            .label(s::CLOSE)
                            .on_click(|_, w, cx| w.close_dialog(cx)),
                    ),
            )
        });
    }
}
