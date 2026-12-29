//! Labels, assignees and reviewers (plan phase 5): a searchable picker in a dialog, from the
//! facts strip and the More menu; label chips in the provider's colours (D7); closing a pull
//! request without merging; editing your own comments. Each change is one typed `Forge` call.

use super::*;
use crate::forge::{Change, Item};
use crate::ui::zoom::px;

/// What a picker chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui::tab) enum PickWhat {
    Labels,
    Assignees,
    Reviewers,
}

impl PickWhat {
    fn title(self) -> &'static str {
        match self {
            PickWhat::Labels => s::PICK_LABELS.get(),
            PickWhat::Assignees => s::PICK_ASSIGNEES.get(),
            PickWhat::Reviewers => s::PICK_REVIEWERS.get(),
        }
    }
}

/// The names `filter` keeps from `options`, chosen ones first, then the rest in order.
pub(in crate::ui::tab) fn picker_rows(
    options: &[String],
    chosen: &[String],
    filter: &str,
) -> Vec<String> {
    let f = filter.trim().to_lowercase();
    let mut all: Vec<String> = chosen.to_vec();
    all.extend(options.iter().filter(|o| !chosen.contains(o)).cloned());
    all.into_iter()
        .filter(|o| f.is_empty() || o.to_lowercase().contains(&f))
        .collect()
}

impl Tab {
    /// Reads the repository's labels and people once (they colour chips and fill pickers).
    pub(in crate::ui::tab) fn load_forge_meta(&mut self, cx: &mut Context<Self>) {
        let caps = self.forge_capabilities();
        if !(caps.labels || caps.assignees) {
            return;
        }
        let Some(gh) = self.gh(cx) else {
            return;
        };
        let Some(st) = self.repo.as_mut() else {
            return;
        };
        if st.github.meta_asked {
            return;
        }
        st.github.meta_asked = true;
        let root = st.repo.root.clone();
        cx.spawn(async move |this, cx| {
            let labels = gh.labels().await.unwrap_or_default();
            let people = if gh.capabilities().assignees {
                gh.assignable_users().await.unwrap_or_default()
            } else {
                Vec::new()
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(st) = this.repo.as_mut().filter(|s| s.repo.root == root) {
                    st.github.labels = labels;
                    st.github.people = people;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A label chip in the provider's colour where it is known (D7), else the plain chip.
    pub(in crate::ui::tab) fn colored_label_chip(
        &self,
        id: impl Into<ElementId>,
        name: String,
        theme: &gpui_kit::component::Theme,
    ) -> Stateful<Div> {
        let colour = self.repo.as_ref().and_then(|st| {
            st.github
                .labels
                .iter()
                .find(|l| l.name == name)
                .and_then(|l| {
                    crate::ui::labels::provider_label_look(&l.color, theme.mode.is_dark())
                })
        });
        let chip = super::pr::label_chip(id, name, theme);
        match colour {
            Some((fill, text)) => chip.bg(fill).text_color(text).border_color(fill),
            None => chip,
        }
    }

    /// Opens the picker for `what` on `on`, starting from `current`.
    pub(in crate::ui::tab) fn open_picker(
        &mut self,
        on: Item,
        what: PickWhat,
        current: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load_forge_meta(cx);
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(s::PICK_FILTER_PH));
        let chosen = Rc::new(RefCell::new(current.clone()));
        let weak = cx.entity().downgrade();
        let first = filter.clone();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let options: Vec<String> = weak
                .upgrade()
                .and_then(|t| {
                    let t = t.read(cx);
                    let g = &t.repo.as_ref()?.github;
                    Some(match what {
                        PickWhat::Labels => g.labels.iter().map(|l| l.name.clone()).collect(),
                        _ => g.people.iter().map(|p| p.login.clone()).collect(),
                    })
                })
                .unwrap_or_default();
            let asked = weak
                .upgrade()
                .and_then(|t| t.read(cx).repo.as_ref().map(|s| s.github.meta_asked))
                .unwrap_or(false);
            let text = filter.read(cx).value().to_string();
            let rows = picker_rows(&options, &chosen.borrow(), &text);
            let mut list = div()
                .id("picker-list")
                .flex()
                .flex_col()
                .gap_1()
                .max_h(px(320.))
                .overflow_y_scrollbar();
            if rows.is_empty() {
                list = list.child(div().text_xs().child(if options.is_empty() && asked {
                    s::PICK_LOADING
                } else {
                    s::PICK_NONE
                }));
            }
            for (i, name) in rows.into_iter().enumerate() {
                let on_now = chosen.borrow().contains(&name);
                let c2 = chosen.clone();
                let n2 = name.clone();
                list = list.child(
                    Checkbox::new(("pick", i))
                        .label(name)
                        .checked(on_now)
                        .on_click(move |c: &bool, window, _| {
                            let mut v = c2.borrow_mut();
                            v.retain(|x| x != &n2);
                            if *c {
                                v.push(n2.clone());
                            }
                            window.refresh();
                        }),
                );
            }
            let (weak, chosen, before) = (weak.clone(), chosen.clone(), current.clone());
            alert
                .title(what.title())
                .width(px(420.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .w_full()
                        .child(Input::new(&filter).cleanable(true))
                        .child(list),
                )
                .confirm()
                .ok_text(s::PICK_SAVE)
                .ok_variant(ButtonVariant::Primary)
                .cancel_text(s::CANCEL)
                .on_ok(move |_, window, cx| {
                    let change = Change::between(&before, &chosen.borrow());
                    let _ =
                        weak.update(cx, |this, cx| this.apply_pick(on, what, change, window, cx));
                    true
                })
        });
        first.update(cx, |i, cx| i.focus(window, cx));
    }

    fn apply_pick(
        &mut self,
        on: Item,
        what: PickWhat,
        change: Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if change.is_empty() {
            return;
        }
        self.gh_action(window, cx, s::GH_DONE.into(), move |gh| async move {
            match what {
                PickWhat::Labels => gh.set_labels(on, &change).await,
                PickWhat::Assignees => gh.set_assignees(on, &change).await,
                PickWhat::Reviewers => gh.request_reviewers(on.number(), &change).await,
            }
        });
    }

    /// A small Edit button for a facts-strip group, where the provider can change it.
    pub(in crate::ui::tab) fn pick_button(
        &self,
        id: &'static str,
        on: Item,
        what: PickWhat,
        current: Vec<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        crate::ui::button::ghost(id, crate::ui::button::Size::Small)
            .label(s::EDIT)
            .tooltip(what.title())
            .disabled(self.busy)
            .on_click(
                cx.listener(move |this, _, w, cx| {
                    this.open_picker(on, what, current.clone(), w, cx)
                }),
            )
            .into_any_element()
    }

    /// Closes the pull request without merging (after asking), or reopens it.
    pub(in crate::ui::tab) fn set_pr_open(
        &mut self,
        number: u64,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let act = move |this: &mut Tab, w: &mut Window, cx: &mut Context<Tab>| {
            this.gh_action(w, cx, s::GH_DONE.into(), move |gh| async move {
                gh.set_change_request_open(number, open).await
            });
        };
        if open {
            act(self, window, cx);
        } else {
            self.confirm(
                window,
                cx,
                s::PR_CLOSE_TITLE.get(),
                s::PR_CLOSE_BODY.into(),
                s::PR_CLOSE.get(),
                act,
            );
        }
    }

    /// Edits one of your comments: the dialog starts from its text.
    pub(in crate::ui::tab) fn edit_comment(
        &mut self,
        on: Item,
        id: String,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.text_dialog_filled(
            window,
            cx,
            (
                s::EDIT_COMMENT_TITLE.get(),
                s::COMMENT_PLACEHOLDER.get(),
                s::PICK_SAVE.get(),
            ),
            Some(s::COMMENT_NEEDS_TEXT.get()),
            Some(body),
            move |this, text, w, cx| {
                let id = id.clone();
                this.gh_action(w, cx, s::GH_DONE.into(), move |gh| async move {
                    gh.edit_comment(on, &id, &text).await
                });
            },
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn picker_rows_put_the_chosen_first_and_filter_by_words() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let rows = super::picker_rows(&s(&["bug", "docs", "ui"]), &s(&["ui"]), "");
        assert_eq!(rows, s(&["ui", "bug", "docs"]));
        assert_eq!(
            super::picker_rows(&s(&["bug", "Docs"]), &[], "do"),
            s(&["Docs"])
        );
        // A chosen name the provider no longer lists still shows, so it can be taken away.
        assert_eq!(
            super::picker_rows(&s(&["a"]), &s(&["gone"]), ""),
            s(&["gone", "a"])
        );
    }
}
