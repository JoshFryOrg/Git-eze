//! The interactive rebase editor's views.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    /// Claude's plan over the list: one line per step with its reason, and Use / Dismiss.
    pub(in crate::ui::tab) fn render_rebase_plan(
        &self,
        ed: &RebaseEditor,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let steps = ed.plan.as_ref()?;
        let theme = cx.theme().clone();
        let lines = steps.iter().rev().enumerate().map(|(i, st)| {
            let subject = ed
                .items
                .iter()
                .find(|it| it.commit.id.starts_with(&st.id) || st.id.starts_with(&it.commit.id))
                .map(|it| it.commit.subject.clone())
                .unwrap_or_default();
            let word = match st.action {
                plan::Action::Pick => s::ACTION_PICK,
                plan::Action::Reword => s::ACTION_REWORD,
                plan::Action::Squash => s::ACTION_SQUASH,
                plan::Action::Fixup => s::ACTION_FIXUP,
            };
            let mut text = format!("{word}: {subject}");
            if let Some(m) = &st.message {
                text.push_str(&format!(" -> {m}"));
            }
            if st.drop_suggested {
                text.push_str(&format!(" ({})", s::AI_PLAN_DROP));
            }
            if !st.reason.is_empty() {
                text.push_str(&format!(". {}", st.reason));
            }
            clip(("rebase-plan-step", i), text)
                .text_xs()
                .text_color(theme.muted_foreground)
        });
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(s::AI_PLAN_TITLE),
                )
                .children(lines)
                .child(
                    crate::ui::pattern::dialog_footer()
                        .child(
                            crate::ui::button::secondary(
                                "rebase-plan-dismiss",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::AI_PLAN_DISMISS)
                            .on_click(cx.listener(|t, _, _, cx| {
                                if let Some(ed) = t.rebase.as_mut() {
                                    ed.plan = None;
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            crate::ui::button::primary(
                                "rebase-plan-use",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::AI_PLAN_USE)
                            .on_click(cx.listener(|t, _, w, cx| t.use_rebase_plan(w, cx))),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(in crate::ui::tab) fn render_rebase(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let busy = self.busy || self.progress.is_some();
        let Some(ed) = self.rebase.as_ref() else {
            return div().into_any_element();
        };
        let n = ed.items.len();
        let title = format!(
            "{}: {} {} {}",
            s::REBASE_TITLE,
            n,
            s::REBASE_ONTO,
            ed.base_label
        );
        let title = if matches!(ed.base, Base::Root) {
            format!("{}: {n}", s::REBASE_TITLE)
        } else {
            title
        };
        let target = ed.message_target();
        let squash_box = target.is_some_and(|t| {
            ed.group_of(t)
                .is_some_and(|g| ed.items[g].iter().any(|i| i.action == TodoAction::Squash))
        });
        let weak = cx.entity().downgrade();
        let rows: Vec<AnyElement> = (0..n)
            .rev()
            .map(|ix| self.rebase_row(ed, ix, &weak, &theme, cx))
            .collect();
        let warnings: Vec<&'static str> = [
            ed.pushed.then_some(s::REBASE_PUSHED),
            self.has_changes().then_some(s::REBASE_DIRTY),
        ]
        .into_iter()
        .flatten()
        .collect();
        let message = ed.message.clone();
        let plan_view = self.render_rebase_plan(ed, cx);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        clip("rebase-title", title)
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary(
                            "rebase-cancel",
                            crate::ui::button::Size::Small,
                        )
                        .label(s::CANCEL)
                        .on_click(cx.listener(|t, _, w, cx| t.close_rebase(w, cx))),
                        true,
                    ))
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::primary("rebase-start", crate::ui::button::Size::Small)
                            .label(s::REBASE_START)
                            .disabled(busy)
                            .on_click(cx.listener(|t, _, w, cx| t.start_rebase(w, cx))),
                        !(busy),
                    )),
            )
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(clip("rebase-help", s::REBASE_HELP)),
            )
            .children(ed.ai.as_ref().map(|a| {
                div().px_3().pb_1().child(a.render(
                    "rebase-ai",
                    s::AI_REBASE_PLAN,
                    s::AI_REBASE_TIP,
                    weak.clone(),
                    &theme,
                ))
            }))
            .children(plan_view)
            .children(warnings.into_iter().enumerate().map(|(i, w)| {
                crate::ui::pattern::banner(crate::ui::pattern::Tone::Warning, cx)
                    .child(clip(("rebase-warn", i), w))
            }))
            .child(
                div()
                    .id("rebase-list")
                    .track_focus(&ed.focus)
                    .key_context("Rebase")
                    .on_action(
                        cx.listener(|t, _: &RebaseSelectUp, w, cx| t.select_row(true, w, cx)),
                    )
                    .on_action(
                        cx.listener(|t, _: &RebaseSelectDown, w, cx| t.select_row(false, w, cx)),
                    )
                    .on_action(
                        cx.listener(|t, _: &RebaseMoveUp, w, cx| t.move_selected(true, w, cx)),
                    )
                    .on_action(
                        cx.listener(|t, _: &RebaseMoveDown, w, cx| t.move_selected(false, w, cx)),
                    )
                    .on_action(
                        cx.listener(|t, _: &SetPick, w, cx| t.set_action(TodoAction::Pick, w, cx)),
                    )
                    .on_action(cx.listener(|t, _: &SetReword, w, cx| {
                        t.set_action(TodoAction::Reword, w, cx)
                    }))
                    .on_action(
                        cx.listener(|t, _: &SetEdit, w, cx| t.set_action(TodoAction::Edit, w, cx)),
                    )
                    .on_action(cx.listener(|t, _: &SetSquash, w, cx| {
                        t.set_action(TodoAction::Squash, w, cx)
                    }))
                    .on_action(
                        cx.listener(|t, _: &SetFixup, w, cx| {
                            t.set_action(TodoAction::Fixup, w, cx)
                        }),
                    )
                    .on_action(
                        cx.listener(|t, _: &SetDrop, w, cx| t.set_action(TodoAction::Drop, w, cx)),
                    )
                    .on_action(cx.listener(|t, _: &StartRebase, w, cx| t.start_rebase(w, cx)))
                    .on_action(cx.listener(|t, _: &CancelRebase, w, cx| t.close_rebase(w, cx)))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .children(rows),
            )
            .when_some(target, |d, _| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(theme.border)
                        .child(div().text_xs().child(if squash_box {
                            s::REBASE_MESSAGE_SQUASH
                        } else {
                            s::REBASE_MESSAGE
                        }))
                        .child(Textarea::new(&message)),
                )
            })
            .into_any_element()
    }

    pub(in crate::ui::tab) fn rebase_row(
        &self,
        ed: &RebaseEditor,
        ix: usize,
        weak: &WeakEntity<Tab>,
        theme: &gpui_kit::component::Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let item = &ed.items[ix];
        let selected = ed.selected == ix;
        let (label, tip) = action_label(item.action);
        let dropped = item.action == TodoAction::Drop;
        let folds = item.action.folds();
        let text: SharedString = format!(
            "{} {}",
            &item.commit.id[..8.min(item.commit.id.len())],
            item.commit.subject
        )
        .into();
        let menu_weak = weak.clone();
        let action_menu = move |mut m: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>| {
            for a in TodoAction::ALL {
                let (l, _) = action_label(a);
                let w = menu_weak.clone();
                m = m.item(crate::ui::menus::item(l).on_click(move |_, window, cx| {
                    let _ = w.update(cx, |t, cx| {
                        if let Some(ed) = t.rebase.as_mut() {
                            ed.selected = ix;
                        }
                        t.set_action(a, window, cx);
                    });
                }));
            }
            m
        };
        div()
            .id(("rebase-row", ix))
            .h(px(super::row_height(cx.theme()) + 4.))
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .overflow_hidden()
            .cursor_pointer()
            .when(selected, |d| d.bg(theme.list_active))
            .when(!selected, |d| d.hover(|s| s.bg(theme.list_hover)))
            .on_click(cx.listener(move |t, _, w, cx| {
                let focus = t.rebase.as_ref().map(|e| e.focus.clone());
                t.rebase_edit(w, cx, |ed| ed.selected = ix);
                if let Some(f) = focus {
                    w.focus(&f, cx);
                }
            }))
            .on_drag(
                DraggedRow {
                    ix,
                    text: text.clone(),
                },
                |d, _, _, cx| cx.new(|_| d.clone()),
            )
            .drag_over::<DraggedRow>(|st, _, _, cx| st.bg(cx.theme().drop_target))
            .on_drop(cx.listener(move |t, d: &DraggedRow, w, cx| t.move_row(d.ix, ix, w, cx)))
            .child(
                div()
                    .flex_none()
                    .text_color(theme.muted_foreground)
                    .child("⋮⋮"),
            )
            .child(
                div().flex_none().w(px(96.)).child(
                    crate::ui::button::split(("rebase-action", ix), crate::ui::button::Size::Small)
                        .button(
                            crate::ui::button::split_part(("rebase-action-b", ix))
                                .label(label)
                                .tooltip(tip),
                        )
                        .dropdown_menu(crate::ui::menus::full(action_menu)),
                ),
            )
            .when(folds, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_color(theme.muted_foreground)
                        .child("↓"),
                )
            })
            .child(
                div()
                    .flex_none()
                    .w(px(64.))
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(item.commit.id[..8.min(item.commit.id.len())].to_string()),
            )
            .child(
                clip(("rebase-subject", ix), item.commit.subject.clone())
                    .flex_1()
                    .when(dropped, |d| {
                        d.line_through().text_color(theme.muted_foreground)
                    }),
            )
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::ghost(("rebase-up", ix), crate::ui::button::Size::Small)
                    .label("↑")
                    .tooltip(s::REBASE_MOVE_UP)
                    .disabled(ix + 1 >= ed.items.len())
                    .on_click(cx.listener(move |t, _, w, cx| t.move_row(ix, ix + 1, w, cx))),
                !(ix + 1 >= ed.items.len()),
            ))
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::ghost(("rebase-down", ix), crate::ui::button::Size::Small)
                    .label("↓")
                    .tooltip(s::REBASE_MOVE_DOWN)
                    .disabled(ix == 0)
                    .on_click(cx.listener(move |t, _, w, cx| {
                        if ix > 0 {
                            t.move_row(ix, ix - 1, w, cx)
                        }
                    })),
                !(ix == 0),
            ))
            .into_any_element()
    }
}
