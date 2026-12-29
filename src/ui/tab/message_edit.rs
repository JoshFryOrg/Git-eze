//! Editing a commit's message where it is read: a click on the message in the right panel (or
//! "Edit commit message…", or F2) puts it in text boxes there. Saving amends the newest commit, or
//! rewrites an older one; what is typed stays until it is saved or cancelled, whatever is selected.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};

use super::*;
use crate::app::repo_view::RewordBlock;
use crate::ui::button::{self, Size};
use crate::ui::keymap::CancelCommitMessage;
use crate::ui::zoom::px;

/// A commit's message being edited.
pub(super) struct MessageEdit {
    pub id: String,
    pub summary: Entity<InputState>,
    pub description: Entity<TextareaState>,
    /// The message as it was, tidied as a saved one is.
    before: String,
    _subs: Vec<Subscription>,
}

/// The message to save from the two boxes; `None` without a first line. Pure.
fn joined(summary: &str, description: &str) -> Option<String> {
    let (summary, body) = (summary.trim(), description.trim());
    match (summary.is_empty(), body.is_empty()) {
        (true, _) => None,
        (false, true) => Some(summary.to_string()),
        (false, false) => Some(format!("{summary}\n\n{body}")),
    }
}

fn why_not(block: RewordBlock) -> &'static str {
    match block {
        RewordBlock::NotOnBranch => s::REBASE_NOT_ON_BRANCH.get(),
        RewordBlock::Merges => s::REBASE_MERGES.get(),
        RewordBlock::Paused => s::REBASE_IN_PROGRESS.get(),
    }
}

impl Tab {
    /// The edit open on the selected commit.
    pub(super) fn message_edit(&self) -> Option<&MessageEdit> {
        let id = &self.repo.as_ref()?.selected_commit()?.id;
        self.message_edits.iter().find(|e| e.id == *id)
    }

    /// Opens commit `id`'s message for editing in the right panel, or says why it cannot be.
    pub(super) fn edit_commit_message(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if let Some(block) = state.reword_block(&id) {
            self.op_error = Some(why_not(block).into());
            cx.notify();
            return;
        }
        let at = state.commits.iter().position(|c| c.id == id);
        if state.selected_commit().is_none_or(|c| c.id != id)
            && let Some(at) = at
        {
            self.select(Selection::Commit(at), cx);
        }
        if let Some(edit) = self.message_edit() {
            edit.summary.update(cx, |i, cx| i.focus(window, cx));
            return;
        }
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let message = repo.commit_message(&id).await;
            let _ = this.update_in(cx, |this, window, cx| match message {
                Ok(m) => {
                    this.open_message_edit(id, &m, None, window, cx);
                    if let Some(e) = this.message_edit() {
                        e.summary.update(cx, |i, cx| i.focus(window, cx));
                    }
                }
                Err(e) => {
                    this.op_error = Some(super::branches::error_text(&e));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Adds the boxes for commit `id`, whose message is `before`, holding `typed` when it comes
    /// from another window.
    fn open_message_edit(
        &mut self,
        id: String,
        before: &str,
        typed: Option<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.message_edits.iter().any(|e| e.id == id) {
            return;
        }
        let (first, rest) = super::staging::split_message(before);
        let before = joined(&first, &rest).unwrap_or_default();
        let (first, rest) = typed.unwrap_or((first, rest));
        let summary = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(s::SUMMARY)
                .default_value(first)
        });
        let description = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 14)
                .placeholder(s::DESCRIPTION)
                .default_value(rest)
        });
        let _subs = vec![
            cx.subscribe_in(&summary, window, move |this, _, ev: &InputEvent, w, cx| {
                this.on_message_typed(ev, true, w, cx)
            }),
            cx.subscribe_in(
                &description,
                window,
                move |this, _, ev: &InputEvent, w, cx| this.on_message_typed(ev, false, w, cx),
            ),
        ];
        self.message_edits.push(MessageEdit {
            id,
            summary,
            description,
            before,
            _subs,
        });
        cx.notify();
    }

    /// Enter saves from the first line (`line`), Ctrl+Enter from either box.
    fn on_message_typed(
        &mut self,
        ev: &InputEvent,
        line: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match ev {
            InputEvent::PressEnter { secondary, .. } if line || *secondary => {
                self.save_message_edit(window, cx)
            }
            InputEvent::Change => cx.notify(),
            _ => {}
        }
    }

    fn typed_message(&self, cx: &App) -> Option<String> {
        let e = self.message_edit()?;
        joined(&e.summary.read(cx).value(), &e.description.read(cx).value())
    }

    pub(super) fn close_message_edit(&mut self, id: &str, cx: &mut Context<Self>) {
        self.message_edits.retain(|e| e.id != id);
        cx.notify();
    }

    fn cancel_message_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.message_edit().map(|e| e.id.clone()) {
            self.close_message_edit(&id, cx);
            self.focus_pane(0, window, cx);
        }
    }

    /// Saves the open edit: the newest commit is amended (staged files stay out of it), an older
    /// one rewritten with those above it. A pushed one asks first. The boxes close only once git
    /// has done it.
    pub(super) fn save_message_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(message), Some(edit)) = (self.typed_message(cx), self.message_edit()) else {
            return;
        };
        if !self.can_act() {
            return;
        }
        let id = edit.id.clone();
        if message == edit.before {
            self.cancel_message_edit(window, cx);
            return;
        }
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if let Some(block) = state.reword_block(&id) {
            self.op_error = Some(why_not(block).into());
            cx.notify();
            return;
        }
        if state.head_id() != Some(id.as_str()) {
            self.reword_older(id, message, window, cx);
            return;
        }
        let repo = state.repo.clone();
        cx.spawn_in(window, async move |this, cx| {
            let pushed = repo.is_pushed(&id).await.unwrap_or(false);
            let _ = this.update_in(cx, |this, window, cx| {
                let go = move |this: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
                    let (id, message, saved) = (id.clone(), message.clone(), id.clone());
                    this.doing(s::REWORDING, "");
                    this.run_write(
                        w,
                        cx,
                        move |r| async move {
                            let done = r.reword_if_head(&id, &message).await;
                            done.map_err(|e| super::branches::error_text(&e))
                        },
                        move |this, _, cx| this.close_message_edit(&saved, cx),
                    );
                };
                if pushed {
                    this.confirm(
                        window,
                        cx,
                        s::EDIT_PUSHED_TITLE.get(),
                        s::EDIT_PUSHED_DESC.to_string(),
                        s::EDIT_ANYWAY.get(),
                        go,
                    );
                } else {
                    go(this, window, cx);
                }
            });
        })
        .detach();
    }

    /// What is typed in every open edit, for the tab's move to another window.
    pub(super) fn message_edits_typed(&self, cx: &App) -> Vec<[String; 4]> {
        let of = |e: &MessageEdit| {
            let (first, rest) = (e.summary.read(cx).value(), e.description.read(cx).value());
            [
                e.id.clone(),
                e.before.clone(),
                first.to_string(),
                rest.to_string(),
            ]
        };
        self.message_edits.iter().map(of).collect()
    }

    pub(super) fn receive_message_edits(
        &mut self,
        edits: Vec<[String; 4]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for [id, before, first, rest] in edits {
            self.open_message_edit(id, &before, Some((first, rest)), window, cx);
        }
    }

    /// The selected commit's message in the right panel: text that a click opens for editing, with
    /// a pencil that does the same, or the boxes while it is being edited.
    pub(super) fn render_commit_message(
        &self,
        id: &str,
        subject: &str,
        body: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(edit) = self.message_edit() {
            return self.render_message_edit(edit, cx);
        }
        let theme = cx.theme().clone();
        let block = self.repo.as_ref().and_then(|s| s.reword_block(id));
        let (clicked, pressed) = (id.to_string(), id.to_string());
        let text = div()
            .id("commit-message-text")
            .debug_selector(|| "commit-message-text".into())
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .radius_row()
            .child(
                // Wraps rather than clips: the whole message is the point of this pane.
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.render_message(&format!("{id}s"), subject, cx)),
            )
            .when(!body.is_empty(), |d| {
                let body = self.render_message(&format!("{id}b"), body, cx);
                d.child(div().text_xs().child(body))
            })
            .when(block.is_none(), |d| {
                let link = self.message_link.clone();
                d.cursor_pointer()
                    .hover(|d| d.bg(theme.list_hover))
                    // Each press starts afresh: a followed link may have kept its own click.
                    .on_mouse_down(MouseButton::Left, move |_, _, _| link.set(false))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, w, cx| {
                        // A link in the message was followed, or text was picked by dragging.
                        if this.message_link.take() || dragged(ev) {
                            return;
                        }
                        this.edit_commit_message(clicked.clone(), w, cx)
                    }))
            });
        let tip = block.map_or(s::MESSAGE_CLICK.get(), why_not);
        div()
            .flex()
            .items_start()
            .gap_1()
            .child(text)
            .child(crate::ui::toolbar::pointer(
                button::ghost("edit-message", Size::Small)
                    .icon(crate::ui::icons::REWORD)
                    .tooltip(tip)
                    .disabled(block.is_some())
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.edit_commit_message(pressed.clone(), w, cx)
                    })),
                block.is_none(),
            ))
            .into_any_element()
    }

    fn render_message_edit(&self, edit: &MessageEdit, cx: &mut Context<Self>) -> AnyElement {
        let ready = self.can_act() && self.typed_message(cx).is_some();
        div()
            .key_context("MessageEdit")
            .on_action(
                cx.listener(|this, _: &CancelCommitMessage, w, cx| this.cancel_message_edit(w, cx)),
            )
            // The panel takes the keyboard on a press anywhere else in it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .gap_2()
            .child(Input::new(&edit.summary))
            .child(Textarea::new(&edit.description))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(crate::ui::toolbar::pointer(
                        button::secondary("message-cancel", Size::Small)
                            .label(s::CANCEL)
                            .on_click(
                                cx.listener(|this, _, w, cx| this.cancel_message_edit(w, cx)),
                            ),
                        true,
                    ))
                    .child(crate::ui::toolbar::pointer(
                        button::primary("message-save", Size::Small)
                            .label(s::SAVE)
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, w, cx| this.save_message_edit(w, cx))),
                        ready,
                    )),
            )
            .into_any_element()
    }
}

/// Whether the pointer moved between press and release: text was picked, not clicked.
fn dragged(ev: &ClickEvent) -> bool {
    let ClickEvent::Mouse(m) = ev else {
        return false;
    };
    let moved = m.up.position - m.down.position;
    moved.x.abs() > px(3.) || moved.y.abs() > px(3.)
}

#[cfg(test)]
mod tests {
    use super::joined;

    #[test]
    fn a_message_needs_a_first_line_and_keeps_the_lines_of_the_rest() {
        assert_eq!(joined("  ", "body"), None);
        assert_eq!(joined(" one ", "\n"), Some("one".into()));
        assert_eq!(joined("one", "- a\n- b\n"), Some("one\n\n- a\n- b".into()));
    }
}
