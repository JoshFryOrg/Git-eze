//! A pull request's Conversation tab, and the comment and review cards it and the issue view show.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    /// Conversation: the description, then each comment and review, oldest first.
    pub(super) fn render_pr_conversation(
        &self,
        view: &PrView,
        d: &PrDetail,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let router = self.link_router(cx);
        let mut out = Vec::new();
        let body: AnyElement = if d.body.trim().is_empty() {
            div()
                .text_color(theme.muted_foreground)
                .child(s::DESCRIPTION_NONE)
                .into_any_element()
        } else {
            crate::ui::markdown::view("pr-body", &d.body, Some(router.clone())).into_any_element()
        };
        out.push(
            self.timeline_card(
                "pr-desc",
                CardHead {
                    login: &d.author.login,
                    time: String::new(),
                    verdict: None,
                    edited: false,
                    action: None,
                },
                body,
                &theme,
            )
            .into_any_element(),
        );
        if self.forge_capabilities().timeline && view.timeline.is_empty() {
            out.push(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(s::TIMELINE_NONE)
                    .into_any_element(),
            );
        }
        for (i, item) in view.timeline.iter().enumerate() {
            out.push(self.timeline_item(
                ("pr-item", i),
                forge_api::Item::ChangeRequest(d.number),
                item,
                &router,
                cx,
            ));
        }
        // Comments on lines, grouped by file and line, with Reply (N3a).
        if self.forge_capabilities().inline_comments && !view.comments.is_empty() {
            out.push(
                crate::ui::pattern::heading(s::LINE_COMMENTS)
                    .pt_2()
                    .into_any_element(),
            );
            out.extend(self.render_line_comments(view, &theme, cx));
        }
        out.extend(self.render_comment_box(cx));
        out
    }

    /// One comment or review as a card.
    pub(in crate::ui::tab) fn timeline_item(
        &self,
        id: impl Into<ElementId>,
        on: forge_api::Item,
        item: &forge_api::TimelineItem,
        router: &crate::ui::markdown::OnRoute,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &cx.theme().clone();
        let id: ElementId = id.into();
        // Your own comments can be edited where the provider allows it.
        let mine = self
            .repo
            .as_ref()
            .and_then(|s| s.github.login())
            .is_some_and(|me| me.eq_ignore_ascii_case(&item.author.login));
        let action = (mine
            && !item.id.is_empty()
            && item.kind == forge_api::TimelineKind::Comment
            && self.forge_capabilities().edit_comments)
            .then(|| {
                let (cid, body) = (item.id.clone(), item.body.clone());
                crate::ui::button::ghost(
                    ElementId::Name(format!("{id:?}-edit").into()),
                    crate::ui::button::Size::Small,
                )
                .label(s::EDIT)
                .tooltip(s::EDIT_COMMENT_TIP)
                .disabled(self.busy)
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.edit_comment(on, cid.clone(), body.clone(), w, cx)
                }))
                .into_any_element()
            });
        let verdict = match &item.kind {
            forge_api::TimelineKind::Comment => None,
            forge_api::TimelineKind::Review(state) => Some(match state.as_str() {
                "APPROVED" => (s::REVIEW_APPROVED, theme.success),
                "CHANGES_REQUESTED" => (s::REVIEW_CHANGES, theme.danger),
                "DISMISSED" => (s::REVIEW_DISMISSED, theme.muted_foreground),
                _ => (s::REVIEW_COMMENTED, theme.muted_foreground),
            }),
        };
        let body: AnyElement = if item.body.trim().is_empty() {
            div().into_any_element()
        } else {
            crate::ui::markdown::view(
                ElementId::Name(format!("{id:?}-body").into()),
                &item.body,
                Some(router.clone()),
            )
            .into_any_element()
        };
        self.timeline_card(
            id,
            CardHead {
                login: &item.author.login,
                time: when(&item.created_at),
                verdict,
                edited: item.edited,
                action,
            },
            body,
            theme,
        )
        .into_any_element()
    }

    pub(in crate::ui::tab) fn timeline_card(
        &self,
        id: impl Into<ElementId>,
        head: CardHead<'_>,
        body: AnyElement,
        theme: &gpui_kit::component::Theme,
    ) -> Stateful<Div> {
        let CardHead {
            login,
            time,
            verdict,
            edited,
            action,
        } = head;
        let mut head = div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .bg(theme.muted)
            .child(self.login_face(login, px(20.), theme))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_sm()
                    .child(login.to_string()),
            );
        if let Some((word, colour)) = verdict {
            head = head.child(
                div()
                    .flex_none()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colour)
                    .child(word),
            );
        }
        head = head.child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(if edited && !time.is_empty() {
                    format!("{time} · {}", s::EDITED)
                } else if edited {
                    s::EDITED.to_string()
                } else {
                    time
                }),
        );
        let head = head.children(action);
        div()
            .id(id)
            .flex()
            .flex_col()
            .min_w_0()
            .radius_box()
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(head)
            .child(div().min_w_0().px_3().py_2().child(body))
    }
}
