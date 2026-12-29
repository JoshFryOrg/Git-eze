//! The issue view in the centre (plan phase 4): the issue's state, labels and assignees, its
//! body as Markdown, its comments, and Comment, Close / Reopen and New issue. Shown when the
//! provider's `Capabilities::issue_view` is on; otherwise an issue opens in the browser.

use super::pr::{CardHead, state_pill, when};
use super::*;
use crate::ui::zoom::px;

/// The issue shown in the centre, per window.
pub(in crate::ui::tab) struct IssueView {
    pub number: u64,
    pub detail: Option<forge_api::IssueDetail>,
    pub error: Option<String>,
}

impl Tab {
    /// Opens an issue of this repository: in the app where the provider can, else in the
    /// browser.
    pub(in crate::ui::tab) fn open_issue(&mut self, number: u64, cx: &mut Context<Self>) {
        if !self.forge_capabilities().issue_view {
            let url = self.repo.as_ref().and_then(|s| {
                s.github
                    .issues
                    .iter()
                    .find(|i| i.number == number)
                    .map(|i| i.url.clone())
            });
            if let Some(u) = url {
                cx.open_url(&u);
            }
            return;
        }
        let Some(gh) = self.gh(cx) else {
            return;
        };
        self.close_diff(cx);
        self.pr_view = None;
        self.log_view = None;
        self.issue_view = Some(IssueView {
            number,
            detail: None,
            error: None,
        });
        self.load_issue(gh, number, cx);
        self.load_forge_meta(cx);
        cx.notify();
    }

    pub(in crate::ui::tab) fn load_issue(
        &mut self,
        gh: Arc<dyn Forge>,
        number: u64,
        cx: &mut Context<Self>,
    ) {
        let kind = gh.kind();
        cx.spawn(async move |this, cx| {
            let result = gh.issue(number).await;
            let _ = this.update(cx, |this, cx| {
                let Some(view) = this.issue_view.as_mut().filter(|v| v.number == number) else {
                    return;
                };
                match result {
                    Ok(d) => {
                        view.detail = Some(d);
                        view.error = None;
                    }
                    Err(e) => view.error = Some(gh_error(kind, e)),
                }
                this.request_login_pictures(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui::tab) fn close_issue_view(&mut self, cx: &mut Context<Self>) {
        if self.issue_view.take().is_some() {
            cx.notify();
        }
    }

    fn comment_issue(&mut self, number: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.text_dialog(
            window,
            cx,
            (
                s::ISSUE_COMMENT_TITLE.get(),
                s::COMMENT_PLACEHOLDER.get(),
                s::SEND.get(),
            ),
            Some(s::COMMENT_PLACEHOLDER.get()),
            move |this, body, w, cx| {
                this.gh_action(w, cx, s::GH_DONE.into(), move |gh| async move {
                    gh.issue_comment(number, &body).await
                })
            },
        );
    }

    fn set_issue_open(
        &mut self,
        number: u64,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.gh_action(window, cx, s::GH_DONE.into(), move |gh| async move {
            gh.set_issue_state(number, open).await
        });
    }

    /// The issue in the centre.
    pub(in crate::ui::tab) fn render_issue(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let view = self.issue_view.as_ref().expect("issue open");
        let close =
            crate::ui::button::icon("issue-close", crate::ui::icons::CLOSE, s::CLOSE, false)
                .on_click(cx.listener(|this, _, _, cx| this.close_issue_view(cx)));
        let pane = div()
            .id("issue-view")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scrollbar()
            .p_3()
            .flex()
            .flex_col()
            .gap_2();
        let Some(d) = view.detail.as_ref() else {
            let text = view
                .error
                .clone()
                .unwrap_or_else(|| s::ISSUE_LOADING.into());
            return pane
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(if view.error.is_some() {
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(theme.danger)
                                .child(text)
                        } else {
                            crate::ui::pattern::loading(text, cx).flex_1()
                        })
                        .child(close),
                )
                .into_any_element();
        };
        let number = d.number;
        let open = d.state == crate::forge::state::OPEN;
        let busy = self.busy || self.progress.is_some();
        let title = div()
            .id("issue-heading")
            .flex_1()
            .min_w_0()
            .text_lg()
            .font_weight(FontWeight::SEMIBOLD)
            .line_clamp(2)
            .text_ellipsis()
            .tooltip(crate::ui::menus::tip(format!("#{} {}", d.number, d.title)))
            .child(format!("#{} {}", d.number, d.title));
        let mut meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(state_pill("issue-state", &d.state, false, &theme))
            .child(
                clip(
                    "issue-author",
                    crate::msg!(
                        "pr-by-login-when",
                        login = d.author.login,
                        when = when(&d.created_at)
                    ),
                )
                .flex_shrink(1.)
                .text_xs()
                .text_color(theme.muted_foreground),
            );
        for (i, l) in d.labels.iter().enumerate() {
            meta = meta.child(self.colored_label_chip(("issue-label", i), l.clone(), &theme));
        }
        let caps = self.forge_capabilities();
        let on = forge_api::Item::Issue(d.number);
        if caps.labels {
            meta = meta.child(self.pick_button(
                "issue-pick-labels",
                on,
                super::pickers::PickWhat::Labels,
                d.labels.clone(),
                cx,
            ));
        }
        if !d.assignees.is_empty() {
            meta = meta.child(
                div()
                    .flex_none()
                    .pl_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(s::ASSIGNEES),
            );
            for (i, a) in d.assignees.iter().enumerate() {
                meta = meta.child(
                    div()
                        .id(("issue-assignee", i))
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(self.login_face(&a.login, px(16.), &theme))
                        .child(div().text_xs().child(a.login.clone())),
                );
            }
        }
        if caps.assignees {
            if d.assignees.is_empty() {
                meta = meta.child(
                    div()
                        .flex_none()
                        .pl_2()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(s::ASSIGNEES),
                );
            }
            meta = meta.child(self.pick_button(
                "issue-pick-assignees",
                on,
                super::pickers::PickWhat::Assignees,
                d.assignees.iter().map(|a| a.login.clone()).collect(),
                cx,
            ));
        }
        let url = d.url.clone();
        let actions = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .child(
                crate::ui::button::primary("issue-comment", crate::ui::button::Size::Small)
                    .label(s::COMMENT)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, w, cx| this.comment_issue(number, w, cx))),
            )
            .child(
                crate::ui::button::secondary("issue-state-btn", crate::ui::button::Size::Small)
                    .label(if open {
                        s::ISSUE_CLOSE
                    } else {
                        s::ISSUE_REOPEN
                    })
                    .disabled(busy)
                    .on_click(
                        cx.listener(move |this, _, w, cx| {
                            this.set_issue_open(number, !open, w, cx)
                        }),
                    ),
            )
            .child(
                crate::ui::button::ghost("issue-more", crate::ui::button::Size::Small)
                    .icon(crate::ui::icons::MORE)
                    .tooltip(s::MORE_ACTIONS)
                    .dropdown_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                        let (u1, u2) = (url.clone(), url.clone());
                        menu.item(
                            crate::ui::menus::item(s::OPEN_IN_BROWSER)
                                .on_click(move |_, _, cx| cx.open_url(&u1)),
                        )
                        .item(
                            crate::ui::menus::item(s::COPY_LINK).on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(u2.clone()))
                            }),
                        )
                        .item(
                            crate::ui::menus::item(s::COPY_CLOSES).on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(format!(
                                    "Closes #{number}"
                                )))
                            }),
                        )
                    })),
            );
        let router = self.link_router(cx);
        let body: AnyElement = if d.body.trim().is_empty() {
            div()
                .text_color(theme.muted_foreground)
                .child(s::DESCRIPTION_NONE)
                .into_any_element()
        } else {
            self.body_view("issue-body", &d.body, &router, cx)
        };
        let mut pane = pane
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(self.login_face(&d.author.login, px(28.), &theme))
                    .child(title)
                    .child(close),
            )
            .child(meta)
            .child(actions);
        if let Some(e) = &view.error {
            pane = pane.child(div().text_xs().text_color(theme.danger).child(e.clone()));
        }
        pane = pane.child(self.timeline_card(
            "issue-desc",
            CardHead {
                login: &d.author.login,
                time: when(&d.created_at),
                verdict: None,
                edited: false,
                action: None,
            },
            body,
            &theme,
        ));
        for (i, c) in d.comments.iter().enumerate() {
            pane = pane.child(self.timeline_item(("issue-item", i), on, c, &router, cx));
        }
        pane.children(self.render_comment_box(cx))
            .into_any_element()
    }

    /// "New issue…": a title and a description; the new issue opens in the app.
    pub(in crate::ui::tab) fn new_issue_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title_in = cx.new(|cx| InputState::new(window, cx).placeholder(s::ISSUE_TITLE_PH));
        let body_in = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(5, 14)
                .placeholder(s::ISSUE_BODY_PH)
        });
        let weak = cx.entity().downgrade();
        let first = title_in.clone();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (weak, t, b) = (weak.clone(), title_in.clone(), body_in.clone());
            alert
                .title(s::NEW_ISSUE_TITLE)
                .width(px(520.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .w_full()
                        .child(Input::new(&t).cleanable(true))
                        .child(Textarea::new(&b)),
                )
                .confirm()
                .ok_text(s::NEW_ISSUE_OK)
                .ok_variant(ButtonVariant::Primary)
                .cancel_text(s::CANCEL)
                .on_ok(move |_, window, cx| {
                    let title = t.read(cx).value().trim().to_string();
                    let body = b.read(cx).value().trim().to_string();
                    let _ = weak.update(cx, |this, cx| {
                        if title.is_empty() {
                            this.op_error = Some(s::ISSUE_NEEDS_TITLE.into());
                            cx.notify();
                        } else {
                            this.create_issue(title, body, window, cx);
                        }
                    });
                    true
                })
        });
        first.update(cx, |i, cx| i.focus(window, cx));
    }

    fn create_issue(
        &mut self,
        title: String,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(gh) = self.gh(cx) else {
            return;
        };
        self.doing(s::CREATING_ISSUE, "");
        self.run_write_with(
            window,
            cx,
            move |_| async move {
                let kind = gh.kind();
                gh.create_issue(&forge_api::NewIssue { title, body })
                    .await
                    .map_err(|e| gh_error(kind, e))
            },
            move |this, url: String, _, cx| {
                this.op_notice = Some(crate::msg!("issue-created-url", url));
                // The new issue's number is the last part of its address.
                if let Some(n) = url.rsplit('/').next().and_then(|n| n.parse().ok()) {
                    this.open_issue(n, cx);
                }
                this.refresh_github(true, cx);
            },
        );
    }
}
