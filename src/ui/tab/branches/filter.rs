//! The box above the left panel: typing in it lists only the branches and tags whose name holds
//! what was typed, every folder and section open meanwhile.

use gpui_kit::component::input::InputEvent;

use super::*;
use crate::ui::keymap::CloseSideFilter;

/// The left panel's filter box.
pub(in crate::ui::tab) struct SideFilter {
    pub input: Entity<InputState>,
    _sub: Subscription,
}

impl SideFilter {
    pub fn new(window: &mut Window, cx: &mut Context<Tab>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(s::SIDE_FILTER_PH));
        let _sub = cx.subscribe(&input, |_, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        });
        Self { input, _sub }
    }
}

/// Whether `name` holds every word of `filter`, in any case. Nothing typed holds in every name.
pub(super) fn matches(name: &str, filter: &str) -> bool {
    let name = name.to_lowercase();
    filter.split_whitespace().all(|w| name.contains(w))
}

impl Tab {
    /// What is typed in the filter box, trimmed and in lower case; empty when it filters nothing.
    pub(in crate::ui::tab) fn side_filter_text(&self, cx: &App) -> String {
        self.side_filter
            .input
            .read(cx)
            .value()
            .trim()
            .to_lowercase()
    }

    /// Puts the keyboard in the filter box, opening the left panel when it is folded.
    pub(in crate::ui::tab) fn focus_side_filter(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.repo.is_none() {
            return;
        }
        if self.panels.folded {
            self.toggle_sidebar(cx);
        }
        self.side_filter
            .input
            .update(cx, |i, cx| i.focus(window, cx));
        cx.notify();
    }

    /// Escape in the box: shows everything again and goes back to the graph.
    fn close_side_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.side_filter
            .input
            .update(cx, |i, cx| i.set_value("", window, cx));
        self.focus_pane(0, window, cx);
        cx.notify();
    }

    /// The line above the left panel's list: the filter box and the fold button.
    pub(super) fn render_side_top(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("SideFilter")
            .on_action(
                cx.listener(|this, _: &CloseSideFilter, w, cx| this.close_side_filter(w, cx)),
            )
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .py_1()
            .child(
                div()
                    .id("side-filter")
                    .debug_selector(|| "side-filter".into())
                    .flex_1()
                    .min_w_0()
                    .child(crate::ui::size::field(
                        Input::new(&self.side_filter.input)
                            .prefix(crate::ui::icons::inline(crate::ui::icons::FILTER))
                            .cleanable(true),
                    )),
            )
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::ghost("fold-sidebar", crate::ui::button::Size::Small)
                    .icon(crate::ui::icons::FOLD_PANEL)
                    .tooltip(s::CMD_TOGGLE_SIDEBAR)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                true,
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn every_word_typed_is_in_the_name_in_any_order_and_case() {
        assert!(matches("fix/1.5.0-Updates", "updates"));
        assert!(matches("fix/1.5.0-updates", "updates fix"));
        assert!(!matches("fix/1.5.0-updates", "feat updates"));
        assert!(matches("main", ""));
    }
}
