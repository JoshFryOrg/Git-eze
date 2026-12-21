//! The pull request view in the centre: a header (title, state, branches, one strip of facts),
//! the actions grouped by purpose (one primary action chosen by state, Review, Check out, and
//! the rest in a menu), and four tabs (D2): Conversation, Commits, Files changed and Checks.

use super::*;
use crate::ui::zoom::px;

/// The pull request view's tabs, in order (Alt+1 to Alt+4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui::tab) enum PrTab {
    #[default]
    Conversation,
    Commits,
    Files,
    Checks,
}

impl PrTab {
    pub const ALL: [PrTab; 4] = [
        PrTab::Conversation,
        PrTab::Commits,
        PrTab::Files,
        PrTab::Checks,
    ];

    fn label(self) -> &'static str {
        match self {
            PrTab::Conversation => s::PR_TAB_CONVERSATION,
            PrTab::Commits => s::COMMITS,
            PrTab::Files => s::FILES_CHANGED,
            PrTab::Checks => s::CHECKS,
        }
    }
}

/// A state pill: the word and its colour, for a change request or an issue.
pub(in crate::ui::tab) fn state_look(
    state: &str,
    draft: bool,
    theme: &gpui_kit::component::Theme,
) -> (&'static str, &'static str, Hsla) {
    use crate::forge::state;
    match state {
        state::MERGED => ("⇲", s::STATE_MERGED, theme.primary),
        state::CLOSED => ("✕", s::STATE_CLOSED, theme.danger),
        _ if draft => ("○", s::DRAFT, theme.muted_foreground),
        _ => ("●", s::STATE_OPEN, theme.success),
    }
}

/// The pill itself: icon and word in the state's colour, on a tint of it.
pub(in crate::ui::tab) fn state_pill(
    id: &'static str,
    state: &str,
    draft: bool,
    theme: &gpui_kit::component::Theme,
) -> Stateful<Div> {
    let (glyph, word, colour) = state_look(state, draft, theme);
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .gap_1()
        .px_2()
        .rounded_full()
        .border_1()
        .border_color(colour)
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour)
        .child(glyph)
        .child(word)
}

/// A branch name in a monospace chip.
pub(in crate::ui::tab) fn branch_chip(
    id: impl Into<ElementId>,
    name: String,
    theme: &gpui_kit::component::Theme,
) -> Stateful<Div> {
    clip_with_tip(id, name.clone(), name)
        .flex_shrink(1.)
        .max_w(px(260.))
        .px_1()
        .radius_row()
        .bg(theme.muted)
        .font_family(theme.mono_font_family.clone())
        .text_xs()
}

/// A label as a chip.
pub(in crate::ui::tab) fn label_chip(
    id: impl Into<ElementId>,
    name: String,
    theme: &gpui_kit::component::Theme,
) -> Stateful<Div> {
    clip_with_tip(id, name.clone(), name)
        .flex_shrink(1.)
        .max_w(px(200.))
        .px_2()
        .rounded_full()
        .border_1()
        .border_color(theme.border)
        .text_xs()
}

/// One group of the facts strip: its heading, then its items.
fn fact(title: &'static str, items: Vec<AnyElement>, theme: &gpui_kit::component::Theme) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1()
        .min_w_0()
        .child(
            div()
                .flex_none()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(title),
        )
        .children(items)
}

/// The top line of a conversation card: who, when, a review's verdict, and whether it was
/// edited.
pub(in crate::ui::tab) struct CardHead<'a> {
    pub login: &'a str,
    pub time: String,
    pub verdict: Option<(&'static str, Hsla)>,
    pub edited: bool,
    /// A button at the end of the line (Edit, for your own comment).
    pub action: Option<AnyElement>,
}

/// When something was written, as "3 h ago"; empty when unreadable.
pub(in crate::ui::tab) fn when(rfc3339: &str) -> String {
    crate::app::time::parse_rfc3339(rfc3339)
        .map(|t| crate::app::time::relative(t, crate::app::time::now()))
        .unwrap_or_default()
}

impl Tab {
    pub(in crate::ui::tab) fn set_pr_tab(&mut self, tab: PrTab, cx: &mut Context<Self>) {
        if let Some(v) = self.pr_view.as_mut()
            && v.tab != tab
        {
            v.tab = tab;
            cx.notify();
        }
    }

    /// The pull request in the centre: header, actions, tabs and the chosen tab.
    pub(in crate::ui::tab) fn render_pr(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let view = self.pr_view.as_ref().expect("pull request open");
        let close = crate::ui::button::icon("pr-close", crate::ui::icons::CLOSE, s::CLOSE, false)
            .on_click(cx.listener(|this, _, _, cx| this.close_pr(cx)));
        let pane = div()
            .id("pr-view")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col();
        let Some(d) = view.detail.as_ref() else {
            let text = view.error.clone().unwrap_or_else(|| s::PR_LOADING.into());
            return pane
                .p_3()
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
        let header = self.render_pr_header(view, d, close, cx);
        let tabs = self.render_pr_tabs(view, d, cx);
        let body = div()
            .id("pr-tab-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .p_3()
            .flex()
            .flex_col()
            .gap_2();
        let body = match view.tab {
            PrTab::Conversation => body.children(self.render_pr_conversation(view, d, cx)),
            PrTab::Commits => body.children(self.render_pr_commits(view, d, cx)),
            PrTab::Files => body.children(self.render_pr_files(view, d, cx)),
            PrTab::Checks => body.children(self.render_pr_checks(view, cx)),
        };
        pane.child(header)
            .child(tabs)
            .child(body)
            .into_any_element()
    }

    fn render_pr_header(
        &self,
        view: &PrView,
        d: &PrDetail,
        close: gpui_kit::component::button::Button,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme().clone();
        // The title wraps to two lines, then ends in "…" with the whole title in its tooltip.
        let title = div()
            .id("pr-heading")
            .flex_1()
            .min_w_0()
            .text_lg()
            .font_weight(FontWeight::SEMIBOLD)
            .line_clamp(2)
            .text_ellipsis()
            .tooltip(crate::ui::menus::tip(format!("#{} {}", d.number, d.title)))
            .child(format!("#{} {}", d.number, d.title));
        let top = div()
            .flex()
            .items_start()
            .gap_2()
            .child(self.login_face(&d.author.login, px(28.), &theme))
            .child(title)
            .child(close);
        let mut branches = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .min_w_0()
            .child(state_pill("pr-state", &d.state, d.is_draft, &theme))
            .child(
                clip("pr-author", format!("{} {}", s::PR_BY, d.author.login))
                    .flex_shrink(1.)
                    .text_xs()
                    .text_color(theme.muted_foreground),
            )
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(s::PR_WANTS_MERGE),
            )
            .child(branch_chip("pr-head-branch", d.head_branch.clone(), &theme))
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(s::PR_INTO),
            )
            .child(branch_chip("pr-base-branch", d.base_branch.clone(), &theme));
        if d.from_fork {
            branches = branches.child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("({})", s::PR_FROM_FORK)),
            );
        }
        // One strip of facts; empty groups are hidden.
        let mut facts = div().flex().flex_wrap().items_center().gap_x_3().gap_y_1();
        let mut reviewers: Vec<AnyElement> = Vec::new();
        for (i, r) in d.reviews.iter().enumerate() {
            let (mark, colour) = match r.state.as_str() {
                "APPROVED" => ("✓", theme.success),
                "CHANGES_REQUESTED" => ("±", theme.danger),
                _ => ("·", theme.muted_foreground),
            };
            reviewers.push(
                div()
                    .id(("pr-reviewer", i))
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.login_face(&r.author.login, px(16.), &theme))
                    .child(div().text_xs().child(r.author.login.clone()))
                    .child(div().text_xs().text_color(colour).child(mark))
                    .into_any_element(),
            );
        }
        for (i, r) in d.review_requests.iter().enumerate() {
            reviewers.push(
                clip_with_tip(
                    ("pr-requested", i),
                    r.who(),
                    format!("{}  ·  {}", r.who(), s::REVIEW_PENDING),
                )
                .text_xs()
                .text_color(theme.muted_foreground)
                .into_any_element(),
            );
        }
        let caps = self.forge_capabilities();
        let on = forge_api::Item::ChangeRequest(d.number);
        let open = d.state == crate::forge::state::OPEN;
        if open && caps.reviewer_requests {
            let asked: Vec<String> = d
                .review_requests
                .iter()
                .filter(|r| !r.login.is_empty())
                .map(|r| r.login.clone())
                .collect();
            reviewers.push(self.pick_button(
                "pr-pick-reviewers",
                on,
                super::pickers::PickWhat::Reviewers,
                asked,
                cx,
            ));
        }
        if !reviewers.is_empty() {
            facts = facts.child(fact(s::REVIEWERS, reviewers, &theme));
        }
        let mut people: Vec<AnyElement> = d
            .assignees
            .iter()
            .enumerate()
            .map(|(i, a)| {
                div()
                    .id(("pr-assignee", i))
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.login_face(&a.login, px(16.), &theme))
                    .child(div().text_xs().child(a.login.clone()))
                    .into_any_element()
            })
            .collect();
        if caps.assignees {
            people.push(self.pick_button(
                "pr-pick-assignees",
                on,
                super::pickers::PickWhat::Assignees,
                d.assignees.iter().map(|a| a.login.clone()).collect(),
                cx,
            ));
        }
        if !people.is_empty() {
            facts = facts.child(fact(s::ASSIGNEES, people, &theme));
        }
        let mut chips: Vec<AnyElement> = d
            .labels
            .iter()
            .enumerate()
            .map(|(i, l)| {
                self.colored_label_chip(("pr-label", i), l.clone(), &theme)
                    .into_any_element()
            })
            .collect();
        if caps.labels {
            chips.push(self.pick_button(
                "pr-pick-labels",
                on,
                super::pickers::PickWhat::Labels,
                d.labels.clone(),
                cx,
            ));
        }
        if !chips.is_empty() {
            facts = facts.child(fact(s::LABELS, chips, &theme));
        }
        if !view.checks.is_empty() {
            let states = view.checks.iter().map(|c| c.check_state());
            let (glyph, colour, words) = check_look(forge_api::rollup(states), &theme);
            facts = facts.child(fact(
                s::CHECKS,
                vec![
                    div()
                        .id("pr-checks-sum")
                        .flex()
                        .gap_1()
                        .text_xs()
                        .cursor_pointer()
                        .child(div().text_color(colour).child(glyph))
                        .child(words)
                        .on_click(cx.listener(|this, _, _, cx| this.set_pr_tab(PrTab::Checks, cx)))
                        .into_any_element(),
                ],
                &theme,
            ));
        }
        if let Some(r) = review_words(&d.review_decision) {
            facts = facts.child(div().text_xs().text_color(theme.muted_foreground).child(r));
        }
        let mut out = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .pt_3()
            .pb_2()
            .child(top)
            .child(branches)
            .child(facts)
            .child(self.render_pr_actions(d, cx))
            .children(self.render_pending_review(d.number, cx));
        if let Some(e) = &view.error {
            out = out.child(div().text_xs().text_color(theme.danger).child(e.clone()));
        }
        out
    }

    /// One primary action chosen by state, then Review, Check out, and a menu for the rest.
    fn render_pr_actions(&self, d: &PrDetail, cx: &mut Context<Self>) -> Div {
        let caps = self.forge_capabilities();
        let busy = self.busy || self.progress.is_some();
        let number = d.number;
        let open = d.state == crate::forge::state::OPEN;
        let draft = d.is_draft;
        let weak = cx.entity().downgrade();
        let call = |f: fn(&mut Tab, u64, &mut Window, &mut Context<Tab>)| {
            let weak = weak.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| f(this, number, window, cx));
            }
        };
        let mut row = div().flex().flex_wrap().items_center().gap_1();
        // The primary action: Ready for review on a draft, else Merge.
        if open && draft && caps.drafts {
            row = row.child(
                crate::ui::button::primary("pr-ready", crate::ui::button::Size::Small)
                    .label(s::MARK_READY)
                    .disabled(busy)
                    .on_click(call(|t, n, w, cx| t.set_pr_draft(n, false, w, cx))),
            );
        } else if open && caps.merge {
            row = row.child(
                crate::ui::button::primary("pr-merge", crate::ui::button::Size::Small)
                    .label(s::MERGE_PR)
                    .disabled(busy)
                    .on_click(call(Tab::merge_pr_dialog)),
            );
        }
        if open && caps.reviews {
            let (w1, w2) = (weak.clone(), weak.clone());
            let changes = caps.request_changes;
            row = row.child(
                crate::ui::button::secondary("pr-review", crate::ui::button::Size::Small)
                    .label(s::REVIEW_MENU)
                    .disabled(busy)
                    .dropdown_caret(true)
                    .dropdown_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                        let (w1, w2) = (w1.clone(), w2.clone());
                        menu.item(crate::ui::menus::item(s::APPROVE).on_click(
                            move |_, window, cx| {
                                let _ = w1.update(cx, |this, cx| {
                                    this.review_pr(number, ReviewKind::Approve, window, cx)
                                });
                            },
                        ))
                        .when(changes, |menu| {
                            menu.item(crate::ui::menus::item(s::REQUEST_CHANGES).on_click(
                                move |_, window, cx| {
                                    let _ = w2.update(cx, |this, cx| {
                                        this.review_pr(
                                            number,
                                            ReviewKind::RequestChanges,
                                            window,
                                            cx,
                                        )
                                    });
                                },
                            ))
                        })
                    })),
            );
        }
        row = row
            .child(
                crate::ui::button::secondary("pr-comment", crate::ui::button::Size::Small)
                    .label(s::COMMENT)
                    .disabled(busy)
                    .on_click(call(Tab::comment_pr)),
            )
            .when(open, |row| {
                row.child(
                    crate::ui::button::secondary("pr-checkout", crate::ui::button::Size::Small)
                        .label(s::CHECKOUT_PR)
                        .disabled(busy)
                        .on_click(call(Tab::checkout_pr)),
                )
            });
        // The rest, in one menu.
        let url = d.url.clone();
        let (w3, w4) = (weak.clone(), weak);
        let to_draft = open && !draft && caps.drafts;
        let ready = open && draft && caps.drafts && caps.merge;
        let closable = caps.close_reopen && d.state != crate::forge::state::MERGED;
        let w5 = w3.clone();
        row.child(
            crate::ui::button::ghost("pr-more", crate::ui::button::Size::Small)
                .icon(crate::ui::icons::MORE)
                .tooltip(s::MORE_ACTIONS)
                .disabled(busy)
                .dropdown_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                    let (u1, u2) = (url.clone(), url.clone());
                    let (w3, w4, w5) = (w3.clone(), w4.clone(), w5.clone());
                    menu.item(
                        crate::ui::menus::item(s::OPEN_IN_BROWSER)
                            .on_click(move |_, _, cx| cx.open_url(&u1)),
                    )
                    .when(closable, |menu| {
                        menu.separator().item(
                            crate::ui::menus::item(if open { s::PR_CLOSE } else { s::PR_REOPEN })
                                .on_click(move |_, window, cx| {
                                    let _ = w5.update(cx, |this, cx| {
                                        this.set_pr_open(number, !open, window, cx)
                                    });
                                }),
                        )
                    })
                    .item(
                        crate::ui::menus::item(s::COPY_LINK).on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(u2.clone()))
                        }),
                    )
                    .when(to_draft, |menu| {
                        menu.separator()
                            .item(crate::ui::menus::item(s::TO_DRAFT).on_click(
                                move |_, window, cx| {
                                    let _ = w3.update(cx, |this, cx| {
                                        this.set_pr_draft(number, true, window, cx)
                                    });
                                },
                            ))
                    })
                    // On a draft the primary button is Ready; merging stays one menu away.
                    .when(ready, |menu| {
                        menu.separator()
                            .item(crate::ui::menus::item(s::MERGE_PR).on_click(
                                move |_, window, cx| {
                                    let _ = w4.update(cx, |this, cx| {
                                        this.merge_pr_dialog(number, window, cx)
                                    });
                                },
                            ))
                    })
                })),
        )
    }

    fn render_pr_tabs(&self, view: &PrView, d: &PrDetail, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let count = |t: PrTab| -> Option<usize> {
            match t {
                PrTab::Conversation => Some(view.timeline.len()),
                PrTab::Commits => Some(d.commits.len()),
                PrTab::Files => Some(d.files.len()),
                PrTab::Checks => Some(view.checks.len()),
            }
        };
        let mut row = div()
            .flex_none()
            .flex()
            .items_end()
            .gap_1()
            .px_3()
            .border_b_1()
            .border_color(theme.border);
        for (i, t) in PrTab::ALL.into_iter().enumerate() {
            let chosen = view.tab == t;
            let label = match count(t) {
                Some(n) if n > 0 => format!("{} {n}", t.label()),
                _ => t.label().to_string(),
            };
            row = row.child(
                div()
                    .id(("pr-tab", i))
                    .px_2()
                    .py_1()
                    .cursor_pointer()
                    .text_sm()
                    .border_b_2()
                    .border_color(if chosen {
                        theme.primary
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .when(chosen, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .when(!chosen, |d| {
                        d.text_color(theme.muted_foreground)
                            .hover(|d| d.text_color(theme.foreground))
                    })
                    .tooltip(crate::ui::menus::tip(format!(
                        "{} (Alt+{})",
                        t.label(),
                        i + 1
                    )))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_pr_tab(t, cx)))
                    .child(label),
            );
        }
        row
    }

    /// Conversation: the description, then each comment and review, oldest first.
    fn render_pr_conversation(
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

    /// Commits by day, oldest first as the provider lists them; each jumps to the graph, and a
    /// commit with more than a subject unfolds its whole message.
    fn render_pr_commits(
        &self,
        view: &PrView,
        d: &PrDetail,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let mut out = Vec::new();
        let mut last_day = String::new();
        for (i, c) in d.commits.iter().enumerate() {
            let day = c.date.get(..10).unwrap_or_default().to_string();
            if !day.is_empty() && day != last_day {
                out.push(
                    div()
                        .pt_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child(day.clone())
                        .into_any_element(),
                );
                last_day = day;
            }
            let has_body = !c.body.is_empty();
            let open = view.unfolded.contains(&c.id);
            let toggle_id = c.id.clone();
            let who = c
                .authors
                .first()
                .map(|a| {
                    if a.login.is_empty() {
                        a.name.clone()
                    } else {
                        a.login.clone()
                    }
                })
                .unwrap_or_default();
            let oid = c.id.clone();
            out.push(
                div()
                    .id(("pr-commit-row", i))
                    .flex()
                    .items_center()
                    .gap_2()
                    .radius_row()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.list_hover))
                    .tooltip(crate::ui::menus::tip(s::SHOW_IN_GRAPH))
                    .on_click(cx.listener(move |this, _, _, cx| this.jump_to_rev(oid.clone(), cx)))
                    .child(self.login_face(&who, px(16.), &theme))
                    .child(clip(("pr-commit", i), c.subject.clone()).flex_1())
                    .when(has_body, |row| {
                        row.child(
                            crate::ui::button::icon(
                                ("pr-commit-unfold", i),
                                if open {
                                    crate::ui::icons::DISCLOSURE_OPEN
                                } else {
                                    crate::ui::icons::DISCLOSURE_CLOSED
                                },
                                if open {
                                    s::COMMIT_FOLD_TIP
                                } else {
                                    s::COMMIT_UNFOLD_TIP
                                },
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.toggle_commit_message(&toggle_id, cx)
                                },
                            )),
                        )
                    })
                    .child(
                        clip(("pr-commit-by", i), who)
                            .flex_shrink(1.)
                            .max_w(px(140.))
                            .text_xs()
                            .text_color(theme.muted_foreground),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(c.id.chars().take(8).collect::<String>()),
                    )
                    .into_any_element(),
            );
            if open && has_body {
                out.push(
                    div()
                        .id(("pr-commit-body", i))
                        .pl_4()
                        .pb_1()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .font_family(theme.mono_font_family.clone())
                        .whitespace_normal()
                        .child(c.body.clone())
                        .into_any_element(),
                );
            }
        }
        out
    }

    fn toggle_commit_message(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(v) = self.pr_view.as_mut() {
            if !v.unfolded.remove(id) {
                v.unfolded.insert(id.to_string());
            }
            cx.notify();
        }
    }

    /// Files changed: each opens in the diff view (with its line comments) once the commits are
    /// on this computer.
    fn render_pr_files(
        &self,
        view: &PrView,
        d: &PrDetail,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let mut out = Vec::new();
        if view.needs_fetch {
            let n = d.number;
            out.push(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .child(s::PR_FILES_NOT_LOCAL),
                    )
                    .child(
                        crate::ui::button::secondary("pr-fetch", crate::ui::button::Size::Small)
                            .label(s::PR_GET_COMMITS)
                            .disabled(self.busy)
                            .on_click(
                                cx.listener(move |this, _, w, cx| this.fetch_pr_commits(n, w, cx)),
                            ),
                    )
                    .into_any_element(),
            );
        }
        let stats: HashMap<&str, (u64, u64)> = d
            .files
            .iter()
            .map(|f| (f.path.as_str(), (f.additions, f.deletions)))
            .collect();
        let commented: std::collections::HashSet<&str> =
            view.comments.iter().map(|c| c.path.as_str()).collect();
        match &view.files {
            Some(files) => {
                out.push(
                    div()
                        .flex()
                        .justify_end()
                        .child(self.view_toggle(cx))
                        .into_any_element(),
                );
                // Path view: one row each; Tree view: folders first, files below them.
                let order: Vec<(usize, Option<(usize, String)>)> = if self.tree_view {
                    crate::app::file_tree::build(files.iter().map(|f| f.path.as_str()))
                        .into_iter()
                        .map(|r| match r {
                            crate::app::file_tree::TreeRow::Folder { depth, name, .. } => {
                                (usize::MAX, Some((depth, name)))
                            }
                            crate::app::file_tree::TreeRow::File { depth, index, .. } => {
                                (index, Some((depth, String::new())))
                            }
                        })
                        .collect()
                } else {
                    (0..files.len()).map(|i| (i, None)).collect()
                };
                for (row, (i, tree)) in order.into_iter().enumerate() {
                    let depth = tree.as_ref().map_or(0, |(d, _)| *d);
                    if i == usize::MAX {
                        let name = tree.map(|(_, n)| n).unwrap_or_default();
                        out.push(
                            clip(("pr-folder", row), format!("{name}/"))
                                .pl(px(12. * depth as f32))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.muted_foreground)
                                .into_any_element(),
                        );
                        continue;
                    }
                    let f = &files[i];
                    let shown = if tree.is_some() {
                        f.path.rsplit('/').next().unwrap_or(&f.path).to_string()
                    } else {
                        f.path.clone()
                    };
                    let src = PatchSource::Range {
                        base: d.base_sha.clone(),
                        head: d.head_sha.clone(),
                        file: f.clone(),
                    };
                    let stat = stats
                        .get(f.path.as_str())
                        .map(|(a, r)| format!("+{a} −{r}"))
                        .unwrap_or_default();
                    out.push(
                        div()
                            .id(("pr-file", i))
                            .flex()
                            .items_center()
                            .gap_2()
                            .pl(px(12. * depth as f32))
                            .radius_row()
                            .cursor_pointer()
                            .hover(|d| d.bg(theme.list_hover))
                            .child(crate::ui::status::mark(&f.status.to_string(), &theme))
                            .child(
                                clip_with_tip(("pr-file-path", i), shown, f.path.clone()).flex_1(),
                            )
                            .when(commented.contains(f.path.as_str()), |d| {
                                d.child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .text_color(theme.warning)
                                        .child("✎"),
                                )
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(stat),
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.open_diff(src.clone(), cx)),
                            )
                            .into_any_element(),
                    );
                }
            }
            None => {
                for (i, f) in d.files.iter().enumerate() {
                    out.push(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(clip(("pr-file-path", i), f.path.clone()).flex_1())
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("+{} −{}", f.additions, f.deletions)),
                            )
                            .into_any_element(),
                    );
                }
            }
        }
        out
    }

    /// Checks, grouped by workflow (pipeline), failing first within each.
    fn render_pr_checks(&self, view: &PrView, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let mut out = Vec::new();
        if view.checks.is_empty() {
            out.push(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::CHECKS_NONE)
                    .into_any_element(),
            );
            return out;
        }
        let mut groups: Vec<(&str, Vec<(usize, &Check)>)> = Vec::new();
        for (i, c) in view.checks.iter().enumerate() {
            match groups.iter_mut().find(|(p, _)| *p == c.pipeline) {
                Some((_, v)) => v.push((i, c)),
                None => groups.push((c.pipeline.as_str(), vec![(i, c)])),
            }
        }
        for (g, (pipeline, mut checks)) in groups.into_iter().enumerate() {
            checks.sort_by_key(|(_, c)| c.check_state() != CheckState::Fail);
            // The pipeline's newest run, when it failed and the provider can run it again.
            let failed_run = self
                .forge_capabilities()
                .check_reruns
                .then(|| {
                    view.runs.iter().find(|r| {
                        r.check_state() == CheckState::Fail
                            && (r.pipeline == pipeline || view.runs.len() == 1)
                    })
                })
                .flatten()
                .cloned();
            let log_run = self
                .forge_capabilities()
                .run_logs
                .then(|| {
                    view.runs
                        .iter()
                        .find(|r| r.pipeline == pipeline || view.runs.len() == 1)
                })
                .flatten()
                .cloned();
            if !pipeline.is_empty() || failed_run.is_some() || log_run.is_some() {
                out.push(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .pt_1()
                        .child(
                            clip(("pr-check-group", g), pipeline.to_string())
                                .flex_1()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.muted_foreground),
                        )
                        .children(log_run.map(|run| {
                            crate::ui::button::ghost(
                                ("pr-run-log", g),
                                crate::ui::button::Size::Small,
                            )
                            .label(s::VIEW_RUN_LOG)
                            .on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.open_run_log(run.clone(), cx)
                                }),
                            )
                        }))
                        .children(failed_run.map(|run| {
                            crate::ui::button::secondary(
                                ("pr-rerun", g),
                                crate::ui::button::Size::Small,
                            )
                            .label(s::RERUN_FAILED_JOBS)
                            .disabled(self.busy)
                            .on_click(cx.listener(
                                move |this, _, w, cx| this.rerun_failed(run.clone(), w, cx),
                            ))
                        }))
                        .into_any_element(),
                );
            }
            for (i, c) in checks {
                let (glyph, colour, words) = check_look(c.check_state(), &theme);
                let link = c.link.clone();
                out.push(
                    div()
                        .id(("pr-check", i))
                        .flex()
                        .items_center()
                        .gap_2()
                        .radius_row()
                        .when(!link.is_empty(), |d| {
                            d.cursor_pointer().hover(|d| d.bg(theme.list_hover))
                        })
                        .child(div().flex_none().w(px(12.)).text_color(colour).child(glyph))
                        .child(
                            clip_with_tip(
                                ("pr-check-name", i),
                                c.name.clone(),
                                format!("{}: {words}", c.name),
                            )
                            .flex_1(),
                        )
                        .on_click(move |_, _, cx| {
                            if crate::ui::markdown::is_web(&link) {
                                cx.open_url(&link)
                            }
                        })
                        .into_any_element(),
                );
            }
        }
        out
    }
}
