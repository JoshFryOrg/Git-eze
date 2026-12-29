//! Review in the app (N3a): comments on lines of a pull request's diff and suggested changes,
//! through `Forge`. The diff is our own diff view (`PatchSource::Range`); the pure parts are in
//! `app::review`.

use super::*;
use crate::app::review;
use crate::forge::{NewReviewComment, suggestion_body};
use crate::ui::zoom::px;

impl Tab {
    /// The open pull request whose files the open diff shows, with the diff's path.
    fn review_target(&self) -> Option<(u64, String, String)> {
        let view = self.pr_view.as_ref()?;
        let d = view.detail.as_ref()?;
        match self.diff_open.as_ref()? {
            PatchSource::Range { head, file, .. } if *head == d.head_sha => {
                Some((view.number, d.head_sha.clone(), file.path.clone()))
            }
            _ => None,
        }
    }

    /// The words beside each new-version line of the open pull request diff that has comments
    /// (N3a); empty when the diff is not a pull request's file.
    pub(super) fn review_marks(&self) -> std::collections::HashMap<u32, String> {
        match (self.review_target(), self.pr_view.as_ref()) {
            (Some((_, _, path)), Some(view)) => review::marks(&view.comments, &path),
            _ => Default::default(),
        }
    }

    /// Answers the thread comment `id` is in (N3a), through `Forge::reply_review_comment`.
    pub(super) fn reply_to_comment(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.forge_capabilities().review_replies {
            return;
        }
        let Some(view) = self.pr_view.as_ref() else {
            return;
        };
        let number = view.number;
        let Some(to) = view.comments.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        self.text_dialog_filled(
            window,
            cx,
            (
                s::REPLY_TITLE.get(),
                s::COMMENT_PLACEHOLDER.get(),
                s::SEND.get(),
            ),
            Some(s::COMMENT_NEEDS_TEXT.get()),
            None,
            move |this, text, w, cx| {
                let to = to.clone();
                this.gh_action(w, cx, s::GH_DONE.into(), move |gh| async move {
                    gh.reply_review_comment(number, &to, &text).await
                });
            },
        );
    }

    /// The open diff is a file of the open pull request.
    pub(super) fn reviewing_diff(&self) -> bool {
        self.review_target().is_some()
    }

    /// Comments on the selected lines of a pull request's diff (Alt+C), or suggests a change to
    /// them (Alt+S): the dialog starts from the lines as they are.
    pub(super) fn comment_on_lines(
        &mut self,
        suggest: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.forge_capabilities().inline_comments {
            return;
        }
        let Some((number, commit, path)) = self.review_target() else {
            self.op_notice = Some(s::REVIEW_OPEN_FROM_PR.into());
            cx.notify();
            return;
        };
        let Some(fp) = self.diff_shown.clone() else {
            return;
        };
        let lines: Vec<&crate::git::patch::PatchLine> = self
            .selected_lines()
            .into_iter()
            .filter_map(|(h, i)| fp.hunks.get(h)?.lines.get(i))
            .collect();
        let Some((start, end, text)) = review::new_side(&lines) else {
            self.op_notice = Some(s::REVIEW_PICK_NEW_LINE.into());
            cx.notify();
            return;
        };
        let (words, initial) = if suggest {
            (
                (
                    s::SUGGEST_TITLE.get(),
                    s::SUGGEST_PLACEHOLDER.get(),
                    s::SEND.get(),
                ),
                Some(text),
            )
        } else {
            (
                (
                    s::LINE_COMMENT_TITLE.get(),
                    s::COMMENT_PLACEHOLDER.get(),
                    s::SEND.get(),
                ),
                None,
            )
        };
        let required = (!suggest).then_some(s::COMMENT_NEEDS_TEXT.get());
        self.text_dialog_filled(
            window,
            cx,
            words,
            required,
            initial,
            move |this, text, w, cx| {
                let body = if suggest {
                    suggestion_body("", &text)
                } else {
                    text
                };
                let c = NewReviewComment {
                    path: path.clone(),
                    start_line: start,
                    line: end,
                    body,
                    commit: commit.clone(),
                };
                // D4: gathered into one review where the provider can, else sent at once.
                if this.forge_capabilities().pending_review {
                    let list = this.pending_reviews.entry(number).or_default();
                    list.push(c);
                    this.op_notice = Some(s::review_pending_count(list.len()));
                    cx.notify();
                    return;
                }
                this.gh_action(w, cx, s::GH_DONE.into(), move |gh| async move {
                    gh.add_review_comment(number, &c).await
                });
            },
        );
    }

    /// The pull request's comments on lines, by file and line; a click opens the file's diff.
    pub(super) fn render_line_comments(
        &self,
        view: &super::github::PrView,
        theme: &gpui_kit::component::Theme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(d) = view.detail.as_ref() else {
            return Vec::new();
        };
        if view.comments.is_empty() {
            return vec![
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::LINE_COMMENTS_NONE)
                    .into_any_element(),
            ];
        }
        let view_can_reply = self.forge_capabilities().review_replies;
        review::threads(&view.comments)
            .into_iter()
            .enumerate()
            .map(|(i, c)| {
                let place = match c.line {
                    Some(l) => format!("{}:{l}", c.path),
                    None => crate::msg!("outdated-path", path = c.path),
                };
                let first = match c.suggestion() {
                    Some(_) => s::SUGGESTED_CHANGE.to_string(),
                    None => c.body.lines().next().unwrap_or_default().to_string(),
                };
                let reply = c.in_reply_to.is_some();
                let id = c.id;
                let can_reply = view_can_reply;
                let file = view
                    .files
                    .as_ref()
                    .and_then(|fs| fs.iter().find(|f| f.path == c.path).cloned());
                let src = file.map(|file| PatchSource::Range {
                    base: d.base_sha.clone(),
                    head: d.head_sha.clone(),
                    file,
                });
                div()
                    .id(("pr-line-comment", i))
                    .flex()
                    .min_h(rems(crate::ui::layout::ROW_BUTTON_H))
                    .items_center()
                    .gap_2()
                    .radius_row()
                    .when(reply, |d| d.pl_4())
                    .when(src.is_some(), |d| {
                        d.cursor_pointer().hover(|d| d.bg(theme.list_hover))
                    })
                    .child(
                        clip(("pr-line-comment-at", i), place)
                            .flex_shrink(1.)
                            .max_w(px(220.))
                            .text_xs()
                            .text_color(theme.muted_foreground),
                    )
                    .child(
                        clip(
                            ("pr-line-comment-text", i),
                            format!("{}: {first}", c.author.login),
                        )
                        .flex_1(),
                    )
                    .when(can_reply, |d| {
                        d.child(
                            crate::ui::button::icon(
                                ("pr-line-comment-reply", i),
                                crate::ui::icons::REPLY,
                                s::REPLY_TIP,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, w, cx| {
                                    cx.stop_propagation();
                                    this.reply_to_comment(id, w, cx)
                                },
                            )),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(src) = src.clone() {
                            this.open_diff(src, cx);
                        }
                    }))
                    .into_any_element()
            })
            .collect()
    }
}
