//! The views of the split-into-commits editor.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::Textarea;

use super::*;
use crate::ui::button::{self, Size};
use crate::ui::toolbar::pointer;
use crate::ui::zoom::px;

/// Lines of one change shown under its row; the rest are counted.
const SHOWN_LINES: usize = 300;

/// The change's lines, as its diff colours them.
fn change_lines(text: &str, theme: &gpui_kit::component::Theme) -> Div {
    // The file's own heading says nothing the row does not.
    let from = text.find("@@ ").unwrap_or(0);
    let lines: Vec<&str> = text[from..].lines().collect();
    let more = lines.len().saturating_sub(SHOWN_LINES);
    let line = |l: &&str| {
        let color = match l.as_bytes().first() {
            Some(b'+') => theme.success,
            Some(b'-') => theme.danger,
            _ => theme.muted_foreground,
        };
        div()
            .whitespace_nowrap()
            .text_color(color)
            .child(l.replace('\t', "    "))
    };
    div()
        .flex()
        .flex_col()
        .px_4()
        .py_1()
        .overflow_hidden()
        .text_xs()
        .font_family(theme.mono_font_family.clone())
        .children(lines.iter().take(SHOWN_LINES).map(line))
        .when(more > 0, |d| {
            d.child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::sc_more_lines(more)),
            )
        })
}

fn subject(g: &Group) -> &str {
    g.message.lines().next().unwrap_or("").trim()
}

impl Tab {
    pub(in crate::ui::tab) fn render_split(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let busy = self.busy || self.progress.is_some();
        let Some(ed) = self.split.as_ref() else {
            return div().into_any_element();
        };
        let left = ed.plan.left();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (ix, g) in ed.plan.groups.iter().enumerate() {
            rows.push(self.split_commit_row(ed, ix, busy, &theme, cx));
            for c in &g.changes {
                rows.push(self.split_change_row(ed, *c, busy, &theme, cx));
            }
        }
        if !left.is_empty() {
            rows.push(
                div()
                    .px_3()
                    .pt_3()
                    .pb_1()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(crate::msg!("sc-left-count", count = left.len()))
                    .into_any_element(),
            );
            for c in &left {
                rows.push(self.split_change_row(ed, *c, busy, &theme, cx));
            }
        }
        let made = ed.plan.made().len();
        let title = crate::msg!("sc-title-commits", made);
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
                        clip("split-title", title)
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(pointer(
                        button::secondary("split-cancel", Size::Small)
                            .label(s::CANCEL)
                            .disabled(busy)
                            .on_click(cx.listener(|t, _, w, cx| t.close_split(w, cx))),
                        !busy,
                    ))
                    .child(pointer(
                        button::primary("split-create", Size::Small)
                            .label(s::SC_CREATE)
                            .loading(self.spins("split-create"))
                            .disabled(busy || made == 0)
                            .on_click(cx.listener(|t, _, w, cx| t.split_create(w, cx))),
                        !busy && made > 0,
                    )),
            )
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(clip("split-help", s::SC_HELP)),
            )
            .child(self.split_list(ed, rows, cx))
            .when(ed.group().is_some(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(theme.border)
                        .child(div().text_xs().child(s::SC_MESSAGE))
                        .child(Textarea::new(&ed.message).disabled(busy)),
                )
            })
            .into_any_element()
    }

    /// The rows, and the keys that work on the selected one.
    fn split_list(
        &self,
        ed: &SplitEditor,
        rows: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let at = ed.at;
        let group = ed.group();
        div()
            .id("split-list")
            .track_focus(&ed.focus)
            .key_context("SplitCommits")
            .on_action(cx.listener(|t, _: &SplitUp, w, cx| t.split_select(false, w, cx)))
            .on_action(cx.listener(|t, _: &SplitDown, w, cx| t.split_select(true, w, cx)))
            .on_action(cx.listener(move |t, _: &SplitMoveUp, w, cx| t.split_step(at, false, w, cx)))
            .on_action(
                cx.listener(move |t, _: &SplitMoveDown, w, cx| t.split_step(at, true, w, cx)),
            )
            .on_action(cx.listener(move |t, _: &SplitShow, w, cx| {
                if let Row::Change(c) = at {
                    t.split_show(c, w, cx);
                }
            }))
            .on_action(cx.listener(move |t, _: &SplitNew, w, cx| {
                if let Row::Change(c) = at {
                    t.split_new(c, w, cx);
                }
            }))
            .on_action(cx.listener(move |t, _: &SplitJoin, w, cx| {
                if let Some(g) = group {
                    t.split_join(g, w, cx);
                }
            }))
            .on_action(cx.listener(move |t, _: &SplitDrop, w, cx| match at {
                Row::Commit(g) => t.split_drop(g, w, cx),
                Row::Change(c) => t.split_put(c, None, w, cx),
            }))
            .on_action(cx.listener(|t, _: &SplitCreate, w, cx| t.split_create(w, cx)))
            .on_action(cx.listener(|t, _: &SplitCancel, w, cx| {
                if !t.busy {
                    t.close_split(w, cx)
                }
            }))
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .children(rows)
    }

    fn split_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ed) = self.split.as_ref() {
            window.focus(&ed.focus.clone(), cx);
        }
    }

    fn split_commit_row(
        &self,
        ed: &SplitEditor,
        ix: usize,
        busy: bool,
        theme: &gpui_kit::component::Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let g = &ed.plan.groups[ix];
        let subject = subject(g);
        let note = match (g.changes.is_empty(), subject.is_empty()) {
            (true, _) => s::SC_EMPTY.to_string(),
            (false, true) => s::SC_NO_MESSAGE.to_string(),
            _ => s::sc_changes(g.changes.len()),
        };
        let last = ix + 1 >= ed.plan.groups.len();
        let step = |id: &'static str, label: &'static str, tip: &'static str, down: bool| {
            let off = busy || if down { last } else { ix == 0 };
            let go = cx.listener(move |t: &mut Self, _: &ClickEvent, w, cx| {
                t.split_step(Row::Commit(ix), down, w, cx)
            });
            pointer(
                button::ghost((id, ix), Size::Small)
                    .label(label)
                    .tooltip(tip)
                    .disabled(off)
                    .on_click(go),
                !off,
            )
        };
        split_row(("split-commit", ix), ed.at == Row::Commit(ix), theme)
            .border_t_1()
            .border_color(theme.border)
            .cursor_pointer()
            .on_click(cx.listener(move |t, _, w, cx| {
                t.split_edit(w, cx, |ed| ed.at = Row::Commit(ix));
                t.split_focus(w, cx);
            }))
            .child(
                clip(("split-subject", ix), s::sc_commit(ix + 1, subject))
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(note),
            )
            .child(step("split-up", "↑", s::SC_UP_TIP.get(), false))
            .child(step("split-down", "↓", s::SC_DOWN_TIP.get(), true))
            .when(ix > 0, |d| {
                d.child(pointer(
                    button::ghost(("split-join", ix), Size::Small)
                        .label(s::SC_MERGE)
                        .tooltip(s::SC_MERGE_TIP)
                        .disabled(busy)
                        .on_click(cx.listener(move |t, _, w, cx| t.split_join(ix, w, cx))),
                    !busy,
                ))
            })
            .child(pointer(
                button::ghost(("split-drop", ix), Size::Small)
                    .label(s::SC_DROP)
                    .tooltip(s::SC_DROP_TIP)
                    .disabled(busy)
                    .on_click(cx.listener(move |t, _, w, cx| t.split_drop(ix, w, cx))),
                !busy,
            ))
            .into_any_element()
    }

    fn split_change_row(
        &self,
        ed: &SplitEditor,
        change: usize,
        busy: bool,
        theme: &gpui_kit::component::Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = ed.open == Some(change);
        let home = ed.plan.home(change);
        let places: Vec<(usize, String)> = ed
            .plan
            .groups
            .iter()
            .enumerate()
            .filter(|(ix, _)| Some(*ix) != home)
            .map(|(ix, g)| (ix, s::sc_commit(ix + 1, subject(g))))
            .collect();
        let weak = cx.entity().downgrade();
        let menu = move |mut m: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>| {
            let put = |name: String, to: Option<usize>| {
                let w = weak.clone();
                PopupMenuItem::new(name).on_click(move |_, window, cx| {
                    let _ = w.update(cx, |t, cx| t.split_put(change, to, window, cx));
                })
            };
            for (ix, name) in &places {
                m = m.item(put(name.clone(), Some(*ix)));
            }
            let w = weak.clone();
            m = m.item(
                PopupMenuItem::new(s::SC_NEW).on_click(move |_, window, cx| {
                    let _ = w.update(cx, |t, cx| t.split_new(change, window, cx));
                }),
            );
            if home.is_some() {
                m = m.separator().item(put(s::SC_LEFT_OUT.into(), None));
            }
            m
        };
        let caret = match open {
            true => crate::ui::icons::DISCLOSURE_OPEN,
            false => crate::ui::icons::DISCLOSURE_CLOSED,
        };
        let row = split_row(
            ("split-change", change),
            ed.at == Row::Change(change),
            theme,
        )
        .cursor_pointer()
        .on_click(cx.listener(move |t, _, w, cx| {
            t.split_show(change, w, cx);
            t.split_focus(w, cx);
        }))
        .child(crate::ui::icons::inline(caret).text_color(theme.muted_foreground))
        .child(clip(("split-path", change), ed.work.path(change).to_string()).flex_1())
        .children(ed.work.piece(change).map(|(n, of)| {
            div()
                .flex_none()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(s::sc_part(n, of))
        }))
        .child(
            button::ghost(("split-move", change), Size::Small)
                .label(s::SC_MOVE)
                .icon(crate::ui::icons::MENU_CARET)
                .disabled(busy)
                .dropdown_menu(crate::ui::menus::full(menu)),
        );
        div()
            .child(row)
            .when(open, |d| {
                d.child(change_lines(&ed.work.text(change), theme))
            })
            .into_any_element()
    }
}

/// A row's frame, as the rebase editor's.
fn split_row(
    id: (&'static str, usize),
    selected: bool,
    theme: &gpui_kit::component::Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .min_h(px(crate::ui::tab::row_height(theme) + 4.))
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .overflow_hidden()
        .when(selected, |d| d.bg(theme.list_active))
        .when(!selected, |d| d.hover(|s| s.bg(theme.list_hover)))
}
