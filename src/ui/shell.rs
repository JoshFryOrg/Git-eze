//! A window's root view: its repository tabs over the active repository view. Each tab is a
//! `Tab`; the repository state behind it is shared with every other window showing the
//! same repository (`app_state`).

use crate::ui::size::Radius as _;
use std::path::PathBuf;

use gpui_kit::component::ActiveTheme;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::app_state;
use super::keymap::{CloseTab, MoveTabToNewWindow, NewTab, NewWindow, NextTab, PrevTab};
use super::labels::clip;
use super::strings as s;
use super::tab::{Tab, TabEvent};
use crate::app::session::WindowSession;
use crate::ui::zoom::px;

/// A tab being dragged along the tab bar.
#[derive(Clone)]
struct DraggedTab {
    ix: usize,
    title: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_3()
            .py_1()
            .radius_box()
            .bg(theme.secondary)
            .border_1()
            .border_color(theme.border)
            .text_sm()
            .child(self.title.clone())
    }
}

pub struct Shell {
    tabs: Vec<Entity<Tab>>,
    active: usize,
    bounds: Option<crate::app::session::Bounds>,
    maximized: bool,
    _subs: Vec<Subscription>,
}

impl Shell {
    pub fn new(
        paths: Vec<PathBuf>,
        active: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            tabs: Vec::new(),
            active: 0,
            bounds: None,
            maximized: false,
            _subs: Vec::new(),
        };
        this.note_bounds(window);
        this._subs
            .push(cx.observe_window_bounds(window, |this, window, cx| {
                this.note_bounds(window);
                cx.defer(app_state::save_session);
            }));
        // Follow the OS between light and dark when the setting says so.
        this._subs
            .push(cx.observe_window_appearance(window, |_, _, cx| {
                cx.defer(app_state::apply_appearance);
            }));
        let handle = window.window_handle();
        let shell = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            // A tab with unsaved edits asks first; the window closes once it is answered.
            let dirty = shell.upgrade().and_then(|sh| {
                let ix = sh
                    .read(cx)
                    .tabs
                    .iter()
                    .position(|t| t.read(cx).editor_dirty())?;
                Some((sh, ix))
            });
            if let Some((sh, ix)) = dirty {
                sh.update(cx, |this, cx| {
                    this.activate_now(ix, window, cx);
                    this.guarded(ix, true, window, cx, move |_, w, cx| {
                        app_state::window_closing(handle, cx);
                        w.remove_window();
                    });
                });
                return false;
            }
            app_state::window_closing(handle, cx);
            true
        });
        if paths.is_empty() {
            this.push_tab(None, window, cx);
        }
        for p in paths {
            this.push_tab(Some(p), window, cx);
        }
        this.active = active.min(this.tabs.len().saturating_sub(1));
        this.focus_active(window, cx);
        this
    }

    fn note_bounds(&mut self, window: &Window) {
        let (b, max) = match window.window_bounds() {
            WindowBounds::Windowed(b) => (b, false),
            WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => (b, true),
        };
        self.bounds = Some(app_state::session_bounds(b));
        self.maximized = max;
    }

    fn push_tab(&mut self, path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let ws = cx.new(|cx| Tab::new(path, window, cx));
        let sub = cx.subscribe_in(&ws, window, |this, ws, ev: &TabEvent, window, cx| {
            match ev {
                TabEvent::Changed => {
                    cx.defer(app_state::save_session);
                    cx.notify();
                }
                TabEvent::Duplicate => {
                    // The repository was already open elsewhere and got the focus: an empty tab
                    // that asked for it goes away.
                    if this.tabs.len() > 1
                        && let Some(ix) = this.index_of(ws.entity_id())
                        && ws.read(cx).root().is_none()
                    {
                        this.close(ix, window, cx);
                    }
                }
            }
        });
        self._subs.push(sub);
        self.tabs.push(ws);
        self.active = self.tabs.len() - 1;
    }

    /// Opens a new tab (a welcome tab when `path` is `None`) and brings it forward.
    pub fn add_tab(&mut self, path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.push_tab(path, window, cx);
        self.focus_active(window, cx);
        cx.defer(app_state::save_session);
        cx.notify();
    }

    /// Every tab for the control channel: its id, repository folder and title.
    pub fn tab_list(&self, cx: &App) -> Vec<(u64, Option<PathBuf>, String)> {
        self.tabs
            .iter()
            .map(|t| {
                let w = t.read(cx);
                (t.entity_id().as_u64(), w.root(), w.tab_title())
            })
            .collect()
    }

    /// The tab in front.
    pub fn active_index(&self) -> usize {
        self.active
    }

    /// Every tab's command log (the control channel's `log-commands`).
    pub fn command_logs(&self, cx: &App) -> Vec<crate::git::CommandLog> {
        self.tabs.iter().map(|t| t.read(cx).command_log()).collect()
    }

    /// The tab at `ix` (UI tests).
    #[cfg(test)]
    pub(crate) fn tab(&self, ix: usize) -> Option<Entity<Tab>> {
        self.tabs.get(ix).cloned()
    }

    pub fn index_of(&self, id: EntityId) -> Option<usize> {
        self.tabs.iter().position(|t| t.entity_id() == id)
    }

    /// Runs `then` once the tab at `ix` has nothing unsaved in its editor: at once, or after
    /// its Save / Discard / Cancel prompt (N2l). `close` says the tab's editor goes too.
    fn guarded(
        &mut self,
        ix: usize,
        close: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(tab) = self.tabs.get(ix).cloned() else {
            return;
        };
        if !tab.read(cx).editor_dirty() {
            then(self, window, cx);
            return;
        }
        let weak = cx.entity().downgrade();
        tab.update(cx, |w, cx| {
            w.ask_leave(
                close,
                Box::new(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| then(this, window, cx));
                }),
                window,
                cx,
            )
        });
    }

    /// Switches to the tab at `ix`, asking first when the tab being left has unsaved edits.
    pub fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix == self.active || ix >= self.tabs.len() {
            return;
        }
        let from = self.active;
        self.guarded(from, false, window, cx, move |this, w, cx| {
            this.activate_now(ix, w, cx)
        });
    }

    fn activate_now(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix < self.tabs.len() {
            self.active = ix;
            self.focus_active(window, cx);
            // The switcher shows this tab's account; terminals follow when that setting is on.
            if let Some(t) = self.tabs.get(ix) {
                t.update(cx, |w, cx| w.follow_terminal_account(cx));
            }
            cx.defer(app_state::save_session);
            cx.notify();
        }
    }

    fn focus_active(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = self.tabs.get(self.active) {
            t.update(cx, |w, cx| w.focus(window, cx));
        }
    }

    /// Closes every tab showing the repository at `root` (its folder was removed).
    pub fn close_repo(
        &mut self,
        root: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = crate::app::hub::key(root);
        while let Some(ix) = self.tabs.iter().position(|t| {
            t.read(cx)
                .root()
                .is_some_and(|r| crate::app::hub::key(&r) == key)
        }) {
            self.close_now(ix, window, cx);
        }
    }

    /// Closes a tab, asking first when its editor has unsaved edits.
    pub fn close(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        // The tab is found again by identity: the list may change while the prompt is open.
        let Some(id) = self.tabs.get(ix).map(|t| t.entity_id()) else {
            return;
        };
        self.guarded(ix, true, window, cx, move |this, w, cx| {
            if let Some(ix) = this.index_of(id) {
                this.close_now(ix, w, cx)
            }
        });
    }

    /// Closes a tab; the last tab of a window becomes a welcome tab.
    fn close_now(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.tabs.len() {
            return;
        }
        self.tabs.remove(ix);
        if self.tabs.is_empty() {
            self.push_tab(None, window, cx);
        }
        if self.active > ix || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.focus_active(window, cx);
        cx.defer(app_state::save_session);
        cx.notify();
    }

    fn step(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.tabs.len() as isize;
        if n > 1 {
            let ix = (self.active as isize + delta).rem_euclid(n) as usize;
            self.activate(ix, window, cx);
        }
    }

    fn reorder(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from == to || from >= self.tabs.len() || to >= self.tabs.len() {
            return;
        }
        let active = self.tabs[self.active].entity_id();
        let t = self.tabs.remove(from);
        self.tabs.insert(to, t);
        self.active = self.index_of(active).unwrap_or(0);
        cx.defer(app_state::save_session);
        cx.notify();
    }

    /// Moves a tab into a new window: its repository, or a welcome tab for a tab with none. A
    /// drag cannot cross windows (the OS keeps the mouse with the window the drag started in),
    /// so this is a menu item, a command, and dropping a tab onto the window below the tab bar.
    pub(crate) fn move_to_new_window(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ix >= self.tabs.len() {
            return;
        }
        let path = self.tabs[ix].read(cx).root();
        let id = self.tabs[ix].entity_id();
        self.guarded(ix, true, window, cx, move |this, window, cx| {
            if let Some(ix) = this.index_of(id) {
                this.close_now(ix, window, cx);
            }
            cx.defer(move |cx| {
                app_state::open_window(
                    WindowSession {
                        tabs: path.into_iter().collect(),
                        ..Default::default()
                    },
                    cx,
                )
            });
        });
    }

    pub(crate) fn move_to_window(
        &mut self,
        ix: usize,
        target: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ix >= self.tabs.len() {
            return;
        }
        let path = self.tabs[ix].read(cx).root();
        let id = self.tabs[ix].entity_id();
        self.guarded(ix, true, window, cx, move |this, window, cx| {
            if let Some(ix) = this.index_of(id) {
                this.close_now(ix, window, cx);
            }
            cx.defer(move |cx| app_state::add_tab_to(target, path, cx));
        });
    }

    /// The window title: the active tab's repository name.
    pub fn title(&self, cx: &App) -> String {
        self.tabs
            .get(self.active)
            .map(|t| t.read(cx).tab_title())
            .unwrap_or_else(|| s::APP_NAME.to_string())
    }

    /// This window for the session file.
    pub fn session(&self, cx: &App) -> WindowSession {
        let mut active = 0;
        let mut tabs = Vec::new();
        for (i, t) in self.tabs.iter().enumerate() {
            if let Some(root) = t.read(cx).root() {
                if i == self.active {
                    active = tabs.len();
                }
                tabs.push(root);
            }
        }
        WindowSession {
            bounds: self.bounds,
            maximized: self.maximized,
            tabs,
            active,
        }
    }

    fn render_tabs(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let this_window = window.window_handle();
        let others = app_state::other_windows(this_window, cx);
        let weak = cx.entity().downgrade();
        div()
            .id("tabs")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .map(crate::ui::size::tab_bar)
            .px_1()
            .gap_1()
            .overflow_hidden()
            .children(self.tabs.iter().enumerate().map(|(ix, t)| {
                let linked = t.read(cx).is_linked_worktree();
                let title: SharedString = t.read(cx).tab_title().into();
                let tip = t
                    .read(cx)
                    .root()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| title.to_string());
                let active = ix == self.active;
                let (w1, others) = (weak.clone(), others.clone());
                let drag = DraggedTab {
                    ix,
                    title: title.clone(),
                };
                div()
                    .id(("tab", ix))
                    // The title bar is the window's drag area: a tab blocks it, so a press drags
                    // the tab rather than the window (maintainer, 2026-12-18: tab moves glitched).
                    .occlude()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_shrink(1.)
                    .min_w(px(60.))
                    .max_w(px(220.))
                    .map(crate::ui::size::header_row)
                    .pl_2()
                    .radius_box()
                    .cursor_pointer()
                    .when(active, |d| d.bg(theme.background))
                    .when(!active, |d| d.hover(|s| s.bg(theme.list_hover)))
                    .when(linked, |d| {
                        d.child(
                            crate::ui::icons::inline(crate::ui::icons::WORKTREE)
                                .mr_1()
                                .text_color(theme.muted_foreground),
                        )
                    })
                    .child(
                        clip(("tab-title", ix), title.to_string())
                            .flex_1()
                            .when(!active, |d| d.text_color(theme.muted_foreground)),
                    )
                    .tooltip(crate::ui::menus::tip(tip.clone()))
                    // The press on × stops here, so it closes the tab without also starting the
                    // tab's drag (maintainer, 2026-12-18).
                    .child(
                        div()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(crate::ui::toolbar::pointer(
                                crate::ui::button::ghost(
                                    ("tab-close", ix),
                                    crate::ui::button::Size::Small,
                                )
                                .label("×")
                                .tooltip(s::CMD_CLOSE_TAB)
                                .on_click(cx.listener(move |this, _, w, cx| this.close(ix, w, cx))),
                                true,
                            )),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| this.activate(ix, w, cx)))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, w, cx| {
                            this.close(ix, w, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .on_drag(drag, |d: &DraggedTab, _, _, cx| cx.new(|_| d.clone()))
                    .drag_over::<DraggedTab>(move |st, _, _, cx| st.bg(cx.theme().list_active))
                    .on_drop(
                        cx.listener(move |this, d: &DraggedTab, _, cx| this.reorder(d.ix, ix, cx)),
                    )
                    .context_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                        let (a, b, c) = (w1.clone(), w1.clone(), w1.clone());
                        let mut menu = menu
                            .item(crate::ui::menus::item(s::CMD_CLOSE_TAB).on_click(
                                move |_, w, cx| {
                                    let _ = a.update(cx, |t, cx| t.close(ix, w, cx));
                                },
                            ))
                            .item(crate::ui::menus::item(s::TAB_CLOSE_OTHERS).on_click(
                                move |_, w, cx| {
                                    let _ = b.update(cx, |t, cx| t.close_others(ix, w, cx));
                                },
                            ))
                            .separator()
                            .item(crate::ui::menus::item(s::TAB_MOVE_NEW_WINDOW).on_click(
                                move |_, w, cx| {
                                    let _ = c.update(cx, |t, cx| t.move_to_new_window(ix, w, cx));
                                },
                            ));
                        for (h, name) in &others {
                            let (h, w2) = (*h, w1.clone());
                            menu = menu.item(
                                crate::ui::menus::item(format!("{} {name}", s::TAB_MOVE_TO))
                                    .on_click(move |_, w, cx| {
                                        let _ =
                                            w2.update(cx, |t, cx| t.move_to_window(ix, h, w, cx));
                                    }),
                            );
                        }
                        menu
                    }))
            }))
            // Blocks the title bar's drag area too, or a real click moves the window instead
            // (0.1.3: "+" did nothing).
            .child(
                div()
                    .id("tab-new-wrap")
                    .occlude()
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::ghost("tab-new", crate::ui::button::Size::Small)
                            .label("+")
                            .tooltip(s::CMD_NEW_TAB)
                            .on_click(cx.listener(|this, _, w, cx| this.add_tab(None, w, cx))),
                        true,
                    )),
            )
    }

    fn close_others(&mut self, keep: usize, window: &mut Window, cx: &mut Context<Self>) {
        // Another tab with unsaved edits asks first, one at a time.
        let Some(kept) = self.tabs.get(keep).map(|t| t.entity_id()) else {
            return;
        };
        if let Some(ix) =
            (0..self.tabs.len()).find(|&i| i != keep && self.tabs[i].read(cx).editor_dirty())
        {
            self.guarded(ix, true, window, cx, move |this, w, cx| {
                if let Some(keep) = this.index_of(kept) {
                    this.close_others(keep, w, cx)
                }
            });
            return;
        }
        if keep < self.tabs.len() {
            let t = self.tabs[keep].clone();
            self.tabs = vec![t];
            self.active = 0;
            self.focus_active(window, cx);
            cx.defer(app_state::save_session);
            cx.notify();
        }
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let window_title = format!(
            "{} - {} {}",
            self.title(cx),
            s::APP_NAME,
            env!("CARGO_PKG_VERSION")
        );
        window.set_window_title(&window_title);
        let body = self.tabs.get(self.active).cloned();
        div()
            .id("shell")
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &NewTab, w, cx| this.add_tab(None, w, cx)))
            .on_action(cx.listener(|this, _: &CloseTab, w, cx| {
                let ix = this.active;
                this.close(ix, w, cx)
            }))
            .on_action(cx.listener(|this, _: &NextTab, w, cx| this.step(1, w, cx)))
            .on_action(cx.listener(|this, _: &PrevTab, w, cx| this.step(-1, w, cx)))
            .on_action(cx.listener(|this, _: &MoveTabToNewWindow, w, cx| {
                let ix = this.active;
                this.move_to_new_window(ix, w, cx)
            }))
            .on_action(|_: &NewWindow, _, cx| app_state::open_window(WindowSession::default(), cx))
            // Ctrl+wheel (Cmd on macOS) zooms, caught before any list scrolls.
            .child(
                canvas(
                    |_, _, _| {},
                    |_, _, window, _| {
                        // A drag lasts only while the left button is held. GPUI starts one on
                        // any move after a press whose release it missed (a click on a tab,
                        // then the tab followed the pointer: maintainer, 2026-12-18), so a move
                        // with the button up ends it.
                        window.on_mouse_event(|e: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture
                                && e.pressed_button != Some(MouseButton::Left)
                                && cx.has_active_drag()
                            {
                                cx.stop_active_drag(window);
                            }
                        });
                        window.on_mouse_event(|e: &ScrollEvent, phase, _, cx| {
                            if phase != DispatchPhase::Capture || !e.modifiers.secondary(cx) {
                                return;
                            }
                            let dy = f32::from(e.delta.pixel_delta(gpui_kit::px(20.)).y);
                            if dy != 0. {
                                crate::ui::tab::zoom_step(cx, dy > 0.);
                                cx.stop_propagation();
                            }
                        })
                    },
                )
                .absolute()
                .size_0(),
            )
            // Our own window bar (maintainer, 2026-12-18): the app icon, the tabs, the title with
            // the version, then the window buttons gpui-kit draws; dragging it moves the window.
            .child(
                gpui_kit::component::TitleBar::new()
                    .child(
                        img(crate::ui::tab::app_icon())
                            .flex_none()
                            .size(px(crate::ui::layout::TITLE_ICON)),
                    )
                    .child(self.render_tabs(window, cx))
                    .child(
                        div()
                            .flex_none()
                            .px_2()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(window_title),
                    ),
            )
            .child(
                div()
                    .id("shell-body")
                    .flex_1()
                    .min_h_0()
                    // A tab dragged out of the tab bar and dropped here tears off into a window.
                    .drag_over::<DraggedTab>(|st, _, _, cx| {
                        st.border_2().border_color(cx.theme().drag_border)
                    })
                    .on_drop(cx.listener(|this, d: &DraggedTab, w, cx| {
                        this.move_to_new_window(d.ix, w, cx)
                    }))
                    .children(body),
            )
    }
}
