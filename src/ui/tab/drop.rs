//! Drag and drop in the graph (N2b): a branch label dragged onto another row. The choices come
//! from the pure `app::drop::choices`; each goes through the same preview (N1b) and confirmation
//! as the branch menu's, and the destructive ones write their backup ref inside the git call
//! (N1c).

use gpui_kit::component::WindowExt as _;

use super::*;
use crate::app::drop::{self, DropAction};
use crate::ui::button::{self, Size};

/// A branch label being dragged: its name and tip, and what the drag shows.
#[derive(Clone)]
pub(super) struct DraggedRef {
    pub name: String,
    pub tip: String,
}

impl Render for DraggedRef {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_2()
            .py_1()
            .radius_box()
            .border_1()
            .border_color(theme.border)
            .bg(theme.list_active)
            .text_sm()
            .text_color(theme.foreground)
            .child(self.name.clone())
    }
}

/// The button text for one choice. Pure.
pub(super) fn choice_label(a: &DropAction, current: &str) -> String {
    match a {
        DropAction::CheckoutMerge { branch, from } => s::drop_checkout_merge(from, branch),
        DropAction::CheckoutRebase { branch, onto } => s::drop_checkout_rebase(branch, onto),
        DropAction::Merge { from } => s::drop_merge(from, current),
        DropAction::Rebase { onto } => s::drop_rebase(current, onto),
        DropAction::CherryPick { branch, .. } => s::drop_cherry_pick(branch, current),
    }
}

impl Tab {
    /// The first local branch label of a row, which a drag from the refs cell carries.
    pub(super) fn draggable_ref(labels: &[Label]) -> Option<DraggedRef> {
        labels
            .iter()
            .find(|l| l.acts() && l.r#ref.kind == RefKind::Branch)
            .map(|l| DraggedRef {
                name: l.r#ref.name.clone(),
                tip: l.r#ref.target.clone(),
            })
    }

    /// A label dropped on graph row `ix` (a commit row): offer what it can do.
    pub(super) fn on_ref_drop(
        &mut self,
        dragged: &DraggedRef,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ix == 0 || !self.can_act() {
            return;
        }
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let Some(commit) = state.commits.get(ix - 1) else {
            return;
        };
        let branch = state.refs_by_target.get(&commit.id).and_then(|refs| {
            refs.iter()
                .find(|r| r.is_head)
                .or_else(|| refs.iter().find(|r| r.kind == RefKind::Branch))
                .map(|r| r.name.clone())
        });
        let target = drop::Target {
            commit: commit.id.clone(),
            branch,
        };
        let current = self.current_branch();
        let head = state.status.as_ref().and_then(|st| st.branch.oid.clone());
        let options = drop::choices(
            &dragged.name,
            &dragged.tip,
            &target,
            current.as_deref(),
            head.as_deref(),
        );
        let Some(current) = current else {
            self.op_notice = Some(s::DND_NEEDS_BRANCH.to_string());
            cx.notify();
            return;
        };
        if options.is_empty() {
            self.op_notice = Some(s::DND_NOTHING.to_string());
            cx.notify();
            return;
        }
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let mut footer = crate::ui::pattern::dialog_footer().child(
                button::secondary("drop-cancel", Size::Regular)
                    .label(s::CANCEL)
                    .on_click(|_, w, cx| w.close_dialog(cx)),
            );
            for (i, a) in options.iter().enumerate() {
                let (weak, a) = (weak.clone(), a.clone());
                let b = if i == 0 {
                    button::primary(("drop-choice", i), Size::Regular)
                } else {
                    button::secondary(("drop-choice", i), Size::Regular)
                };
                footer = footer.child(b.label(choice_label(&a, &current)).on_click(
                    move |_, w, cx| {
                        w.close_dialog(cx);
                        let a = a.clone();
                        let _ = weak.update(cx, |this, cx| this.run_drop(a, w, cx));
                    },
                ));
            }
            dialog
                .title(s::DND_TITLE)
                .child(div().text_sm().child(s::DND_BODY))
                .footer(footer)
        });
    }

    pub(super) fn run_drop(&mut self, a: DropAction, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            DropAction::CheckoutMerge { branch, from } => {
                let base = s::drop_checkout_merge(&from, &branch);
                self.confirm_with_preview(
                    window,
                    cx,
                    crate::git::preview::Risky::MergeInto {
                        branch: branch.clone(),
                        from: from.clone(),
                    },
                    (s::MERGE_TITLE.get(), s::MERGE_OK.get()),
                    base,
                    move |this, w, cx| {
                        let (branch, from) = (branch.clone(), from.clone());
                        this.run_long(s::MERGING, w, cx, move |r, _| async move {
                            let r = &r;
                            r.checkout_and_merge(&branch, &from).await
                        });
                    },
                );
            }
            DropAction::CheckoutRebase { branch, onto } => {
                let base = s::drop_checkout_rebase(&branch, &onto);
                self.confirm_with_preview(
                    window,
                    cx,
                    crate::git::preview::Risky::RebaseBranch {
                        branch: branch.clone(),
                        onto: onto.clone(),
                    },
                    (s::REBASE_ASK_TITLE.get(), s::REBASE_OK.get()),
                    base,
                    move |this, w, cx| {
                        let (branch, onto) = (branch.clone(), onto.clone());
                        this.run_long(s::REBASING, w, cx, move |r, _| async move {
                            let r = &r;
                            r.checkout_and_rebase(&branch, &onto).await
                        });
                    },
                );
            }
            DropAction::Merge { from } => self.merge_branch(from, window, cx),
            DropAction::Rebase { onto } => self.rebase_onto(onto, window, cx),
            DropAction::CherryPick { commit, branch } => {
                self.cherry_pick_previewed(commit, branch, window, cx)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::choice_label;
    use crate::app::drop::DropAction;

    #[test]
    fn every_choice_names_both_branches() {
        let m = choice_label(&DropAction::Merge { from: "f".into() }, "main");
        assert!(m.contains('f') && m.contains("main"));
        let r = choice_label(&DropAction::Rebase { onto: "f".into() }, "main");
        assert!(r.contains('f') && r.contains("main"));
        let c = choice_label(
            &DropAction::CherryPick {
                commit: "abc".into(),
                branch: "feat".into(),
            },
            "main",
        );
        assert!(c.contains("feat") && c.contains("main"));
    }
}
