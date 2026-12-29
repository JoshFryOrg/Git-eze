//! The comment box under a pull request's or issue's conversation (plan phase 2): Markdown in a
//! growing text box, sent with the button or Ctrl+Enter, and cleared only once the provider took
//! it, so a refused comment is never lost. Also the Issues section's Open / Closed / Mine filter.

use super::*;
use crate::app::github_state::IssueFilter;

/// The comment box's text state.
pub(in crate::ui::tab) fn comment_box(
    window: &mut Window,
    cx: &mut Context<Tab>,
) -> Entity<TextareaState> {
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(3, 12)
            .placeholder(s::COMMENT_PLACEHOLDER)
    })
}

impl Tab {
    /// The box and its Comment button, at the end of a conversation.
    pub(in crate::ui::tab) fn render_comment_box(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let input = self.comment_box.clone()?;
        let theme = cx.theme().clone();
        let busy = self.busy || self.progress.is_some();
        Some(
            div()
                .id("comment-box")
                .key_context("CommentBox")
                .on_action(cx.listener(|this, _: &SendComment, w, cx| this.send_comment(w, cx)))
                .flex()
                .flex_col()
                .gap_1()
                .pt_1()
                .child(Textarea::new(&input))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(s::COMMENT_BOX_HINT),
                        )
                        .child(
                            crate::ui::button::primary(
                                "comment-send",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::COMMENT_BOX_SEND)
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, w, cx| this.send_comment(w, cx))),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Sends the box's text to the open pull request or issue; the box empties once it is sent.
    pub(in crate::ui::tab) fn send_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.comment_box.clone() else {
            return;
        };
        let body = input.read(cx).value().trim().to_string();
        if body.is_empty() || self.busy {
            return;
        }
        let pr = self.pr_view.as_ref().map(|v| v.number);
        let issue = self.issue_view.as_ref().map(|v| v.number);
        let Some(gh) = self.gh(cx) else {
            return;
        };
        self.doing(s::SENDING, "");
        self.run_write(
            window,
            cx,
            move |_| async move {
                let kind = gh.kind();
                let r = match (pr, issue) {
                    (Some(n), _) => gh.comment(n, &body).await,
                    (None, Some(n)) => gh.issue_comment(n, &body).await,
                    (None, None) => Ok(()),
                };
                r.map_err(|e| gh_error(kind, e))
            },
            move |this, window, cx| {
                input.update(cx, |i, cx| i.set_value("", window, cx));
                this.op_notice = Some(s::GH_DONE.into());
                this.reload_pr(cx);
            },
        );
    }

    /// Shows `f`'s issues; the closed ones are read when chosen.
    pub(in crate::ui::tab) fn set_issue_filter(&mut self, f: IssueFilter, cx: &mut Context<Self>) {
        self.issue_filter = f;
        if f == IssueFilter::Closed {
            self.load_closed_issues(cx);
        }
        cx.notify();
    }

    fn load_closed_issues(&mut self, cx: &mut Context<Self>) {
        let Some(gh) = self.gh(cx) else {
            return;
        };
        let Some(root) = self.repo.as_ref().map(|s| s.repo.root.clone()) else {
            return;
        };
        let kind = gh.kind();
        cx.spawn(async move |this, cx| {
            let result = gh.closed_issues().await;
            let _ = this.update(cx, |this, cx| {
                let Some(st) = this.repo.as_mut().filter(|s| s.repo.root == root) else {
                    return;
                };
                match result {
                    Ok(list) => st.github.closed_issues = list,
                    Err(e) => st.github.error = Some(gh_error(kind, e)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The Open / Closed / Mine buttons over the Issues section's rows.
    pub(in crate::ui::tab) fn render_issue_filters(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = |id: &'static str,
                      label: &'static str,
                      tip: &'static str,
                      f: IssueFilter,
                      cx: &mut Context<Self>| {
            crate::ui::button::choice(id, self.issue_filter == f, crate::ui::button::Size::Small)
                .label(label)
                .tooltip(tip)
                .on_click(cx.listener(move |this, _, _, cx| this.set_issue_filter(f, cx)))
        };
        div()
            .flex()
            .flex_wrap()
            .gap_1()
            .px_1()
            .child(button(
                "isf-open",
                s::ISSUE_OPEN.get(),
                s::ISSUE_OPEN_TIP.get(),
                IssueFilter::Open,
                cx,
            ))
            .child(button(
                "isf-closed",
                s::ISSUE_CLOSED.get(),
                s::ISSUE_CLOSED_TIP.get(),
                IssueFilter::Closed,
                cx,
            ))
            .child(button(
                "isf-mine",
                s::ISSUE_MINE.get(),
                s::ISSUE_MINE_TIP.get(),
                IssueFilter::Mine,
                cx,
            ))
            .into_any_element()
    }
}
