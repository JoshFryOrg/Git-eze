//! The terminal under the graph and the diff: one per tab, opened only when asked for, with its
//! header, its height, and the questions it asks. The screen itself is `ui::terminal`.

use super::*;
use crate::ui::terminal::{Begin, TerminalEvent, TerminalView};
use crate::ui::zoom::px;

/// The tab's terminal, and where its top edge is being dragged.
#[derive(Default)]
pub(super) struct Dock {
    panel: Option<Panel>,
    drag: Option<HeightDrag>,
}

struct Panel {
    view: Entity<TerminalView>,
    /// Shown; hidden, the shell keeps running.
    shown: bool,
    /// The repository it was started for.
    root: PathBuf,
    /// The code the shell ended with, once it has.
    ended: Option<Option<i32>>,
    _sub: Subscription,
}

#[derive(Clone, Copy)]
struct HeightDrag {
    start_y: f32,
    start: f32,
    now: f32,
}

/// What a tab moved to another window takes along: the shell, still running.
pub(super) struct MovedTerminal {
    view: Entity<TerminalView>,
    shown: bool,
    root: PathBuf,
    ended: Option<Option<i32>>,
}

/// The programs a question names, the first few of them.
pub(super) fn named(running: &[String]) -> String {
    const MOST: usize = 4;
    let mut names: Vec<&str> = running.iter().map(String::as_str).collect();
    names.sort_unstable();
    names.dedup();
    let more = names.len().saturating_sub(MOST);
    names.truncate(MOST);
    let mut out = names.join(", ");
    if more > 0 {
        out.push_str(&s::term_and_more(more));
    }
    out
}

/// Asks before programs running in a terminal are ended, then does `then`.
pub fn ask_to_end(
    running: &[String],
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    let body = s::term_end_body(&named(running));
    let then = std::cell::RefCell::new(Some(then));
    crate::ui::modal::ask(
        window,
        cx,
        crate::ui::modal::Ask {
            title: s::TERM_END_TITLE.into(),
            ok: s::TERM_END_OK.into(),
            main: crate::ui::modal::Main::Danger,
        },
        move |_, _| crate::ui::modal::text(body.clone()),
        None,
        move |window, cx| {
            if let Some(then) = then.take() {
                then(window, cx);
            }
        },
    );
}

impl Tab {
    /// The programs running in this tab's terminal, hidden or shown.
    pub fn terminal_running(&self, cx: &App) -> Vec<String> {
        self.dock
            .panel
            .as_ref()
            .map(|p| p.view.read(cx).running())
            .unwrap_or_default()
    }

    pub(super) fn terminal_shown(&self) -> bool {
        self.dock.panel.as_ref().is_some_and(|p| p.shown)
    }

    /// The shortcut and the palette: opens it, else gives it the keyboard, else hides it.
    pub(super) fn on_toggle_terminal(
        &mut self,
        _: &ToggleTerminal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let has_keys = self
            .dock
            .panel
            .as_ref()
            .is_some_and(|p| p.shown && p.view.read(cx).focus.is_focused(window));
        if has_keys {
            self.hide_terminal(window, cx);
        } else {
            self.show_terminal(window, cx);
        }
    }

    /// The toolbar's button: shows or hides it.
    pub(super) fn click_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.terminal_shown() {
            self.hide_terminal(window, cx);
        } else {
            self.show_terminal(window, cx);
        }
    }

    pub(super) fn on_leave_terminal(
        &mut self,
        _: &LeaveTerminal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_pane(0, window, cx);
    }

    fn hide_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.dock.panel {
            p.shown = false;
        }
        self.focus_pane(0, window, cx);
    }

    fn show_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &mut self.dock.panel {
            Some(p) => {
                p.shown = true;
                window.focus(&p.view.read(cx).focus.clone(), cx);
                cx.notify();
            }
            None => self.start_terminal(window, cx),
        }
    }

    /// Starts the user's shell in the open repository's folder, in place of any before it.
    fn start_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // While a folder is being opened, it is not known to be a repository yet.
        if self.opening.is_some() {
            return;
        }
        let Some(root) = self.root() else {
            return;
        };
        let begin = Begin {
            shell: self.settings.terminal_shell.clone(),
            folder: root.clone(),
            env: self.account_env(cx),
        };
        let view = cx.new(|cx| TerminalView::new(begin, cx));
        window.focus(&view.read(cx).focus.clone(), cx);
        self.dock.panel = Some(Panel {
            _sub: self.follow_terminal(&view, window, cx),
            view,
            shown: true,
            root,
            ended: None,
        });
        cx.notify();
    }

    /// The account chosen for this repository, for `gh`, `glab` and `az` typed in the terminal:
    /// the folder their sign-in is kept in, never a token. Gitea's `tea` is left alone: its
    /// folder is chosen by `XDG_CONFIG_HOME`, which would move every program's settings.
    fn account_env(&self, cx: &App) -> Vec<(String, String)> {
        let Some(target) = self.forge_target(cx) else {
            return Vec::new();
        };
        let name = crate::forge::accounts::config_env(target.kind);
        match name.zip(target.config_dir) {
            Some((name, dir)) if name != "XDG_CONFIG_HOME" => {
                vec![(name.to_string(), dir.display().to_string())]
            }
            _ => Vec::new(),
        }
    }

    fn follow_terminal(
        &self,
        view: &Entity<TerminalView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(view, window, |this, view, e, window, cx| match e {
            TerminalEvent::PasteAsk(text) => {
                let (view, text) = (view.downgrade(), text.clone());
                let lines = text.lines().count();
                this.confirm_as(
                    window,
                    cx,
                    gpui_kit::component::button::ButtonVariant::Primary,
                    (s::TERM_PASTE_TITLE.get(), s::TERM_PASTE.get()),
                    s::term_paste_body(lines),
                    move |_, window, cx| {
                        let _ = view.update(cx, |v, cx| {
                            window.focus(&v.focus, cx);
                            v.paste_now(&text, cx);
                        });
                    },
                );
            }
            TerminalEvent::LinkAsk(address) => {
                let url = address.clone();
                this.confirm_as(
                    window,
                    cx,
                    gpui_kit::component::button::ButtonVariant::Primary,
                    (s::TERM_LINK_TITLE.get(), s::TERM_LINK_OK.get()),
                    s::term_link_body(address),
                    move |_, _, cx| cx.open_url(&url),
                );
            }
            TerminalEvent::Ended(code) => this.terminal_ended(*code, window, cx),
        })
    }

    /// A shell left with `exit` takes its panel along; one that failed stays to be read.
    fn terminal_ended(&mut self, code: Option<i32>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &mut self.dock.panel else {
            return;
        };
        if p.view.read(cx).session().is_none_or(|s| s.failed()) {
            p.ended = Some(code);
        } else {
            self.end_terminal(window, cx);
        }
        cx.notify();
    }

    /// Ends the shell and takes the panel away.
    fn end_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_keys = self
            .dock
            .panel
            .take()
            .is_some_and(|p| p.view.read(cx).focus.is_focused(window));
        if had_keys {
            self.focus_pane(0, window, cx);
        }
        cx.notify();
    }

    /// Does `then` once nothing is running in the terminal, or the user says it may end.
    fn when_terminal_free(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: fn(&mut Self, &mut Window, &mut Context<Self>),
    ) {
        let running = self.terminal_running(cx);
        if running.is_empty() {
            return then(self, window, cx);
        }
        let weak = cx.entity().downgrade();
        ask_to_end(&running, window, cx, move |window, cx| {
            let _ = weak.update(cx, |this, cx| then(this, window, cx));
        });
    }

    /// Takes the running terminal out, for a tab that moves to another window.
    pub(super) fn hand_over_terminal(&mut self) -> Option<MovedTerminal> {
        let p = self.dock.panel.take()?;
        Some(MovedTerminal {
            view: p.view,
            shown: p.shown,
            root: p.root,
            ended: p.ended,
        })
    }

    pub(super) fn receive_terminal(
        &mut self,
        moved: Option<MovedTerminal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dock.panel = moved.map(|m| Panel {
            _sub: self.follow_terminal(&m.view, window, cx),
            view: m.view,
            shown: m.shown,
            root: m.root,
            ended: m.ended,
        });
    }

    /// The panel's height: as dragged, else as remembered, leaving room for what is above it.
    fn terminal_height(&self, window: &Window, cx: &App) -> f32 {
        let wanted = match self.dock.drag {
            Some(d) => d.now,
            None => app_state::settings(cx).layout.terminal_height,
        };
        let room = crate::ui::zoom::unzoom(window.viewport_size().height);
        layout::terminal_height(wanted, room)
    }

    /// The terminal, when it is shown.
    pub(super) fn render_terminal(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.repo.as_ref()?;
        let panel = self.dock.panel.as_ref().filter(|p| p.shown)?;
        let height = self.terminal_height(window, cx);
        let theme = cx.theme();
        Some(
            div()
                .id("terminal")
                .relative()
                .flex_none()
                .h(px(height))
                .border_t_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .child(self.terminal_header(panel, cx))
                .child(div().flex_1().min_h_0().child(panel.view.clone()))
                .child(self.terminal_edge(height, cx))
                .into_any_element(),
        )
    }

    fn terminal_header(&self, panel: &Panel, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::ui::button::{self, Size};
        let theme = cx.theme().clone();
        let view = panel.view.read(cx);
        let (over, shell) = (view.over(), view.session().map(|s| s.shell.clone()));
        let elsewhere = self.root().is_some_and(|r| r != panel.root);
        let folder = panel.root.display().to_string();
        let muted = |d: Div| d.text_color(theme.muted_foreground);
        div()
            .px_3()
            .map(crate::ui::size::header_row)
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .text_xs()
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(s::TERM_TITLE),
            )
            .children(shell.map(|name| muted(div()).flex_none().child(name)))
            .child(
                muted(div())
                    .flex_1()
                    .min_w_0()
                    .child(clip("terminal-folder", folder)),
            )
            .when_some(panel.ended, |d, code| {
                d.child(
                    div()
                        .flex_none()
                        .text_color(theme.danger)
                        .child(s::term_ended(code)),
                )
            })
            .when(over || elsewhere, |d| {
                let (label, tip) = if over {
                    (s::TERM_AGAIN, s::TERM_AGAIN_TIP)
                } else {
                    (s::TERM_HERE, s::TERM_HERE_TIP)
                };
                d.child(crate::ui::toolbar::pointer(
                    button::ghost("terminal-start", Size::Small)
                        .label(label)
                        .tooltip(tip)
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.when_terminal_free(w, cx, Self::start_terminal)
                        })),
                    true,
                ))
            })
            .child(crate::ui::toolbar::pointer(
                button::icon(
                    "terminal-close",
                    crate::ui::icons::CLOSE,
                    s::TERM_CLOSE,
                    false,
                )
                .on_click(
                    cx.listener(|this, _, w, cx| {
                        this.when_terminal_free(w, cx, Self::end_terminal)
                    }),
                ),
                true,
            ))
    }

    /// The strip along the top edge that the mouse drags.
    fn terminal_edge(&self, height: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let line = cx.theme().drag_border;
        let dragging = self.dock.drag.is_some();
        div()
            .id("terminal-edge")
            .absolute()
            .left_0()
            .right_0()
            .top(px(-layout::SPLITTER / 2.))
            .h(px(layout::SPLITTER))
            .cursor(CursorStyle::ResizeUpDown)
            .occlude()
            .when(dragging, |d| d.bg(line))
            .hover(|d| d.bg(line))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.dock.drag = Some(HeightDrag {
                        start_y: crate::ui::zoom::unzoom(e.position.y),
                        start: height,
                        now: height,
                    });
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    /// The pointer moved or was let go anywhere in the tab while the edge is held.
    pub(super) fn drag_terminal(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(d) = &mut self.dock.drag else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            self.drop_terminal_edge(cx);
            return;
        }
        d.now = d.start + d.start_y - crate::ui::zoom::unzoom(e.position.y);
        cx.notify();
    }

    pub(super) fn drop_terminal_edge(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.dock.drag.take() {
            let height = d.now.max(layout::TERMINAL_MIN);
            app_state::update_settings(cx, |s| s.layout.terminal_height = height);
            cx.notify();
        }
    }

    /// The terminal's view (UI tests).
    #[cfg(test)]
    pub(crate) fn terminal_view(&self) -> Option<Entity<TerminalView>> {
        self.dock.panel.as_ref().map(|p| p.view.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::named;

    #[test]
    fn a_question_names_a_few_programs_once_each() {
        let of = |names: &[&str]| named(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&["node", "cargo", "node"]), "cargo, node");
        assert_eq!(of(&["f", "e", "d", "c", "b", "a"]), "a, b, c, d and 2 more");
    }
}
