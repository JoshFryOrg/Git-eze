//! The last error, above the panes, with the step it asks for beside it.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    /// The last error, in the flow above the panes (it stays until dismissed).
    pub(in crate::ui::tab) fn render_banners(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div().flex_none().when_some(
            self.op_error
                .clone()
                .filter(|e| super::history::shows_as_error(e)),
            |d, e| {
                let behind = e == s::ERR_BEHIND.get();
                let not_there = e == s::ERR_NOT_ON_SERVER.get();
                // The branch to choose another place for, when its own has a different name.
                let renamed = (e == s::ERR_OTHER_NAME.get())
                    .then(|| self.head_ref().map(|r| r.name.clone()))
                    .flatten();
                let says_next = behind || not_there || renamed.is_some();
                d.child(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Danger, cx)
                        .items_start()
                        .child(
                            div()
                                .id("op-error")
                                .flex_1()
                                .min_w_0()
                                .max_h(px(110.))
                                .overflow_y_scrollbar()
                                .child(e),
                        )
                        // A refused push: the step it asks for, where it asks for it.
                        .when(behind, |d| {
                            d.child(crate::ui::toolbar::pointer(
                                crate::ui::button::secondary(
                                    "error-pull",
                                    crate::ui::button::Size::Small,
                                )
                                .icon(crate::ui::icons::PULL)
                                .label(s::PULL)
                                .disabled(self.busy)
                                .on_click(cx.listener(
                                    |this, _, w, cx| this.pull(this.settings.pull_mode, w, cx),
                                )),
                                !self.busy,
                            ))
                        })
                        .when(not_there, |d| {
                            d.child(crate::ui::toolbar::pointer(
                                crate::ui::button::secondary(
                                    "error-push",
                                    crate::ui::button::Size::Small,
                                )
                                .icon(crate::ui::icons::PUSH)
                                .label(s::PUSH)
                                .disabled(self.busy)
                                .on_click(cx.listener(|this, _, w, cx| this.push(false, w, cx))),
                                !self.busy,
                            ))
                        })
                        .when_some(renamed, |d, branch| {
                            d.child(crate::ui::toolbar::pointer(
                                crate::ui::button::secondary(
                                    "error-syncs",
                                    crate::ui::button::Size::Small,
                                )
                                .label(s::SET_UPSTREAM_MENU)
                                .disabled(self.busy)
                                .on_click(cx.listener(
                                    move |this, _, w, cx| this.set_upstream(branch.clone(), w, cx),
                                )),
                                !self.busy,
                            ))
                        })
                        .when(self.ai_available(cx) && !says_next, |d| {
                            d.child(crate::ui::toolbar::pointer(
                                crate::ui::button::secondary(
                                    "explain-error",
                                    crate::ui::button::Size::Small,
                                )
                                .icon(crate::ui::icons::AI)
                                .label(s::AI_EXPLAIN)
                                .tooltip(s::AI_EXPLAIN_TIP)
                                .disabled(self.busy)
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.ai_explain_error(w, cx)),
                                ),
                                !self.busy,
                            ))
                        })
                        .child(crate::ui::toolbar::pointer(
                            crate::ui::button::secondary(
                                "dismiss-error",
                                crate::ui::button::Size::Small,
                            )
                            .icon(crate::ui::icons::CLOSE)
                            .label(s::DISMISS)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.op_error = None;
                                cx.notify();
                            })),
                            true,
                        )),
                )
            },
        )
    }
}
