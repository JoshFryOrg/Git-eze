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
            PrTab::Conversation => s::PR_TAB_CONVERSATION.get(),
            PrTab::Commits => s::COMMITS.get(),
            PrTab::Files => s::FILES_CHANGED.get(),
            PrTab::Checks => s::CHECKS.get(),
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
        state::MERGED => ("⇲", s::STATE_MERGED.get(), theme.primary),
        state::CLOSED => ("✕", s::STATE_CLOSED.get(), theme.danger),
        _ if draft => ("○", s::DRAFT.get(), theme.muted_foreground),
        _ => ("●", s::STATE_OPEN.get(), theme.success),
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
        .map(|t| crate::ui::strings::ago(t, crate::app::time::now()))
        .unwrap_or_default()
}

/// The Review button and its menu: approve, and request changes where the provider has it.
fn pr_review_button(
    number: u64,
    changes: bool,
    busy: bool,
    weak: WeakEntity<Tab>,
) -> impl IntoElement {
    let (w1, w2) = (weak.clone(), weak.clone());
    crate::ui::button::secondary("pr-review", crate::ui::button::Size::Small)
        .label(s::REVIEW_MENU)
        .disabled(busy)
        .dropdown_caret(true)
        .dropdown_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
            let (w1, w2) = (w1.clone(), w2.clone());
            menu.item(
                crate::ui::menus::item(s::APPROVE).on_click(move |_, window, cx| {
                    let _ = w1.update(cx, |this, cx| {
                        this.review_pr(number, ReviewKind::Approve, window, cx)
                    });
                }),
            )
            .when(changes, |menu| {
                menu.item(crate::ui::menus::item(s::REQUEST_CHANGES).on_click(
                    move |_, window, cx| {
                        let _ = w2.update(cx, |this, cx| {
                            this.review_pr(number, ReviewKind::RequestChanges, window, cx)
                        });
                    },
                ))
            })
        }))
}

/// What the pull request's More menu offers.
struct PrMore {
    number: u64,
    open: bool,
    url: String,
    closable: bool,
    to_draft: bool,
    ready: bool,
}

/// The More button: open or copy the link, close or reopen, move to or from draft.
fn pr_more_button(more: PrMore, busy: bool, weak: WeakEntity<Tab>) -> impl IntoElement {
    let PrMore {
        number,
        open,
        url,
        closable,
        to_draft,
        ready,
    } = more;
    let (w3, w4) = (weak.clone(), weak);
    let w5 = w3.clone();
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
                    crate::ui::menus::item(if open { s::PR_CLOSE } else { s::PR_REOPEN }).on_click(
                        move |_, window, cx| {
                            let _ = w5
                                .update(cx, |this, cx| this.set_pr_open(number, !open, window, cx));
                        },
                    ),
                )
            })
            .item(
                crate::ui::menus::item(s::COPY_LINK).on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(u2.clone()))
                }),
            )
            .when(to_draft, |menu| {
                menu.separator()
                    .item(
                        crate::ui::menus::item(s::TO_DRAFT).on_click(move |_, window, cx| {
                            let _ = w3
                                .update(cx, |this, cx| this.set_pr_draft(number, true, window, cx));
                        }),
                    )
            })
            // On a draft the primary button is Ready; merging stays one menu away.
            .when(ready, |menu| {
                menu.separator()
                    .item(
                        crate::ui::menus::item(s::MERGE_PR).on_click(move |_, window, cx| {
                            let _ =
                                w4.update(cx, |this, cx| this.merge_pr_dialog(number, window, cx));
                        }),
                    )
            })
        }))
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
                clip(
                    "pr-author",
                    crate::msg!("pr-by-login", login = d.author.login),
                )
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
                    .child(crate::msg!("pr-from-fork-both")),
            );
        }
        if let Some(n) = view.behind.filter(|n| *n > 0) {
            let number = d.number;
            branches =
                branches
                    .child(div().flex_none().text_xs().text_color(theme.warning).child(
                        crate::msg!("pr-behind", count = n, base = d.base_branch.clone()),
                    ))
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary("pr-update", crate::ui::button::Size::Small)
                            .label(s::PR_UPDATE_BRANCH)
                            .tooltip(crate::msg!("pr-update-tip", base = d.base_branch.clone()))
                            .disabled(self.busy)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.gh_action(w, cx, s::PR_UPDATED.into(), move |gh| async move {
                                    gh.update_branch(number).await
                                })
                            })),
                        !self.busy,
                    ));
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
                    crate::msg!("review-pending-who", who = r.who()),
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
            facts = facts.child(fact(s::REVIEWERS.get(), reviewers, &theme));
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
            facts = facts.child(fact(s::ASSIGNEES.get(), people, &theme));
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
            facts = facts.child(fact(s::LABELS.get(), chips, &theme));
        }
        if !view.checks.is_empty() {
            let states = view.checks.iter().map(|c| c.check_state());
            let (glyph, colour, words) = check_look(forge_api::rollup(states), &theme);
            facts = facts.child(fact(
                s::CHECKS.get(),
                vec![
                    div()
                        .id("pr-checks-sum")
                        .flex()
                        .gap_1()
                        .text_xs()
                        .radius_row()
                        .cursor_pointer()
                        .hover(|d| d.bg(theme.list_hover))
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
            row = row.child(pr_review_button(
                number,
                caps.request_changes,
                busy,
                weak.clone(),
            ));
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
        let closable = caps.close_reopen && d.state != crate::forge::state::MERGED;
        let more = PrMore {
            number,
            open,
            url: d.url.clone(),
            closable,
            to_draft: open && !draft && caps.drafts,
            ready: open && draft && caps.drafts && caps.merge,
        };
        row.child(pr_more_button(more, busy, weak))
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
}

mod changes;
mod checks;
mod conversation;
