//! The pending review (D4): comments on lines gathered while reading the diff, then sent as one
//! review with an optional verdict, so the author gets one notice. Shown as a strip under the
//! pull request's header while any are waiting.

use super::*;

impl Tab {
    /// The strip: how many comments wait, Submit review (with its verdicts) and throw away.
    pub(in crate::ui::tab) fn render_pending_review(
        &self,
        number: u64,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let n = self.pending_reviews.get(&number).map_or(0, Vec::len);
        if n == 0 {
            return None;
        }
        let caps = self.forge_capabilities();
        let busy = self.busy || self.progress.is_some();
        let weak = cx.entity().downgrade();
        let pick = move |verdict: Option<ReviewKind>| {
            let weak = weak.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.submit_review_dialog(number, verdict, window, cx)
                });
            }
        };
        let (approve, changes, discard) = (
            pick(Some(ReviewKind::Approve)),
            pick(Some(ReviewKind::RequestChanges)),
            cx.listener(move |this, _, _, cx| this.discard_pending_review(number, cx)),
        );
        let can_change = caps.request_changes;
        Some(
            crate::ui::pattern::banner(crate::ui::pattern::Tone::Warning, cx)
                .gap_2()
                .px_2()
                .radius_box()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .child(s::review_pending_count(n)),
                )
                .child(
                    crate::ui::button::primary("review-submit", crate::ui::button::Size::Small)
                        .label(s::REVIEW_SUBMIT)
                        .disabled(busy)
                        .on_click(pick(None))
                        .dropdown_caret(true)
                        .dropdown_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                            let (a, c) = (approve.clone(), changes.clone());
                            menu.item(crate::ui::menus::item(s::REVIEW_SUBMIT_APPROVE).on_click(a))
                                .when(can_change, |m| {
                                    m.item(
                                        crate::ui::menus::item(s::REVIEW_SUBMIT_CHANGES)
                                            .on_click(c),
                                    )
                                })
                        })),
                )
                .child(
                    crate::ui::button::ghost("review-discard", crate::ui::button::Size::Small)
                        .label(s::REVIEW_DISCARD)
                        .disabled(busy)
                        .on_click(discard),
                )
                .into_any_element(),
        )
    }

    fn discard_pending_review(&mut self, number: u64, cx: &mut Context<Self>) {
        if self.pending_reviews.remove(&number).is_some() {
            self.op_notice = Some(s::REVIEW_DISCARDED.into());
            cx.notify();
        }
    }

    /// Asks for the summary, then sends the waiting comments and the verdict as one review.
    fn submit_review_dialog(
        &mut self,
        number: u64,
        verdict: Option<ReviewKind>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let required = matches!(verdict, Some(ReviewKind::RequestChanges))
            .then_some(s::CHANGES_NEED_TEXT.get());
        self.text_dialog(
            window,
            cx,
            (
                s::REVIEW_SUBMIT_TITLE.get(),
                s::REVIEW_SUMMARY_PH.get(),
                s::SEND.get(),
            ),
            required,
            move |this, body, w, cx| this.submit_review(number, verdict, body, w, cx),
        );
    }

    fn submit_review(
        &mut self,
        number: u64,
        verdict: Option<ReviewKind>,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let comments = self
            .pending_reviews
            .get(&number)
            .cloned()
            .unwrap_or_default();
        let Some(gh) = self.gh(cx) else {
            return;
        };
        let commit = comments
            .first()
            .map(|c| c.commit.clone())
            .unwrap_or_default();
        let sent = comments.len();
        let review = forge_api::NewReview {
            verdict,
            body,
            commit,
            comments,
        };
        self.doing(s::SENDING, "");
        self.run_write(
            window,
            cx,
            move |_| async move {
                let kind = gh.kind();
                gh.submit_review(number, &review)
                    .await
                    .map_err(|e| gh_error(kind, e))
            },
            move |this, _, cx| {
                // Only what was sent goes: a comment added meanwhile stays waiting.
                if let Some(list) = this.pending_reviews.get_mut(&number) {
                    list.drain(..sent.min(list.len()));
                    if list.is_empty() {
                        this.pending_reviews.remove(&number);
                    }
                }
                this.op_notice = Some(s::REVIEW_SENT.into());
                this.reload_pr(cx);
            },
        );
    }
}
