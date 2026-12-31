//! A window's root view: its repository tabs over the active repository view. Each tab is a
//! `Tab`; the repository state behind it is shared with every other window showing the
//! same repository (`app_state`).

use crate::ui::size::Radius as _;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::ActiveTheme;
use gpui_kit::component::menu::{ContextMenu, ContextMenuExt as _, PopupMenu};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::app_state;
use super::keymap::{
    CloseTab, MoveTabToNewWindow, NewTab, NewWindow, NextTab, PrevTab, Quit, ReopenTab,
};
use super::labels::clip;
use super::strings as s;
use super::tab::{Moved, Tab, TabEvent, TabMark};
use super::tab_ghost::{Ghost, GhostWindow};
use crate::app::session::WindowSession;
use crate::app::tab_drag::{self, Place, Rect, Target};
use crate::ui::zoom::px;

mod drag;
#[cfg(test)]
mod ui_tests_drag;
pub use drag::Landed;
pub(crate) use drag::from_screen;

/// What quitting goes on to once a window has nothing left to lose.
type Then = Box<dyn FnOnce(&mut App)>;

/// How many closed tabs a window can bring back.
const CLOSED_KEPT: usize = 20;

pub struct Shell {
    tabs: Vec<Entity<Tab>>,
    active: usize,
    /// The folders of tabs closed in this window, the last one last (Reopen closed tab).
    closed: Vec<PathBuf>,
    bounds: Option<crate::app::session::Bounds>,
    maximized: bool,
    drag: Option<drag::Drag>,
    drawn: Rc<RefCell<drag::Drawn>>,
    /// A tab dragged from another window would land here, among this window's tabs.
    landing: Option<usize>,
    /// When this window last came to the front (a counter): higher is nearer the front.
    pub front: u64,
    _subs: Vec<Subscription>,
}

impl Shell {
    pub fn new(
        paths: Vec<PathBuf>,
        active: usize,
        moved: Option<Moved>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            tabs: Vec::new(),
            active: 0,
            closed: Vec::new(),
            bounds: None,
            maximized: false,
            drag: None,
            drawn: Default::default(),
            landing: None,
            front: app_state::next_front(cx),
            _subs: Vec::new(),
        };
        this._subs
            .push(cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.front = app_state::next_front(cx);
                }
            }));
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
            let may = shell.update(cx, |this, cx| this.may_close(window, cx));
            if may.unwrap_or(true) {
                app_state::window_closing(handle, cx);
                return true;
            }
            false
        });
        if let Some(moved) = moved {
            this.push_moved(moved, 0, window, cx);
        } else if paths.is_empty() {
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
        // A tab behind the front one is not drawn, so the bar follows its mark here.
        let mut mark = ws.read(cx).tab_mark();
        self._subs.push(cx.observe(&ws, move |_, ws, cx| {
            let now = ws.read(cx).tab_mark();
            if now != mark {
                mark = now;
                cx.notify();
            }
        }));
        self.tabs.push(ws);
        self.active = self.tabs.len() - 1;
    }

    /// Opens a new tab (a welcome tab when `path` is `None`) and brings it forward.
    pub fn add_tab(&mut self, path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        // An empty tab lists the repositories folder: as it is now.
        if path.is_none() {
            app_state::scan_repos_folder(cx);
        }
        self.push_tab(path, window, cx);
        self.focus_active(window, cx);
        cx.defer(app_state::save_session);
        cx.notify();
    }

    /// Opens each dropped folder, a file's own folder for a file: in the front tab when it is
    /// empty, else in new ones. One already open is brought forward.
    fn open_dropped(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            // The disk is asked off the UI thread.
            let folders = cx
                .background_spawn(async move {
                    let mut out: Vec<PathBuf> = Vec::new();
                    for p in paths {
                        let folder = match p.parent() {
                            Some(parent) if !p.is_dir() => parent.to_path_buf(),
                            _ => p,
                        };
                        if !out.contains(&folder) {
                            out.push(folder);
                        }
                    }
                    out
                })
                .await;
            let _ = handle.update(cx, |_, window, cx| {
                for folder in folders {
                    let Ok(Some(tab)) = this.read_with(cx, |s, _| s.tabs.get(s.active).cloned())
                    else {
                        return;
                    };
                    tab.update(cx, |t, cx| t.open_dropped(folder, window, cx));
                }
            });
        })
        .detach();
    }

    /// Every tab for the control channel: its id, repository folder and title.
    pub fn tab_list(&self, cx: &App) -> Vec<(u64, Option<PathBuf>, String)> {
        self.tabs
            .iter()
            .map(|t| {
                let w = t.read(cx);
                (t.entity_id().as_u64(), w.root(), w.tab_title(cx))
            })
            .collect()
    }

    /// Whether the tab with this id is the one in front here.
    pub fn shows(&self, id: gpui_kit::EntityId) -> bool {
        self.tabs
            .get(self.active)
            .is_some_and(|t| t.entity_id() == id)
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

    /// Whether the window can close now. When a tab has unsaved edits, or something runs in a
    /// terminal, it asks instead, and closes the window itself once everything is answered.
    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(ix) = self.tabs.iter().position(|t| t.read(cx).editor_dirty()) {
            self.activate_now(ix, window, cx);
            self.guarded(ix, true, window, cx, |this, w, cx| {
                if this.may_close(w, cx) {
                    close_window(w, cx);
                }
            });
            return false;
        }
        let ids = self.tabs.iter().map(|t| t.entity_id()).collect::<Vec<_>>();
        self.terminals_free(&ids, window, cx, |_, w, cx| close_window(w, cx))
    }

    /// Does `then` once nothing here would be lost by quitting: unsaved edits and programs running
    /// in terminals are asked about first, in this window, and Cancel ends it there.
    pub fn before_quit(&mut self, window: &mut Window, cx: &mut Context<Self>, then: Then) {
        if let Some(ix) = self.tabs.iter().position(|t| t.read(cx).editor_dirty()) {
            window.activate_window();
            self.activate_now(ix, window, cx);
            self.guarded(ix, true, window, cx, |this, w, cx| {
                this.before_quit(w, cx, then)
            });
            return;
        }
        let ids: Vec<_> = self.tabs.iter().map(|t| t.entity_id()).collect();
        let then = Rc::new(RefCell::new(Some(then)));
        let answered = then.clone();
        let go = move |then: &RefCell<Option<Then>>, cx: &mut App| {
            if let Some(then) = then.borrow_mut().take() {
                cx.defer(then);
            }
        };
        if self.terminals_free(&ids, window, cx, move |_, _, cx| go(&answered, cx)) {
            go(&then, cx);
        } else {
            window.activate_window();
        }
    }

    /// The programs running in the terminals of this window's tabs, `except` one (a tab that asks
    /// from inside its own update cannot be read).
    pub fn terminals_running(&self, except: EntityId, cx: &App) -> Vec<String> {
        self.tabs
            .iter()
            .filter(|t| t.entity_id() != except)
            .flat_map(|t| t.read(cx).terminal_running(cx))
            .collect()
    }

    /// Whether nothing runs in the terminals of the tabs `ids`; else it asks, and does `then`
    /// when they may end.
    fn terminals_free(
        &mut self,
        ids: &[EntityId],
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> bool {
        let running: Vec<String> = self
            .tabs
            .iter()
            .filter(|t| ids.contains(&t.entity_id()))
            .flat_map(|t| t.read(cx).terminal_running(cx))
            .collect();
        if running.is_empty() {
            return true;
        }
        let weak = cx.entity().downgrade();
        super::tab::terminal::ask_to_end(&running, window, cx, move |window, cx| {
            let _ = weak.update(cx, |this, cx| then(this, window, cx));
        });
        false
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
        moving: Option<gpui_kit::EntityId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = crate::app::hub::key(root);
        while let Some(ix) = self.tabs.iter().position(|t| {
            let shows = |r: PathBuf| crate::app::hub::key(&r) == key;
            let tab = t.read(cx);
            tab.root().is_some_and(shows) && !tab.editor_dirty() && Some(t.entity_id()) != moving
        }) {
            self.close_now(ix, window, cx);
        }
    }

    /// Closes a tab, asking first when its editor has unsaved edits or its terminal is busy.
    pub fn close(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        // The tab is found again by identity: the list may change while the prompt is open.
        let Some(id) = self.tabs.get(ix).map(|t| t.entity_id()) else {
            return;
        };
        self.guarded(ix, true, window, cx, move |this, w, cx| {
            let close = move |this: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
                if let Some(ix) = this.index_of(id) {
                    this.remember_closed(ix, cx);
                    this.close_now(ix, w, cx)
                }
            };
            if this.terminals_free(&[id], w, cx, close) {
                close(this, w, cx);
            }
        });
    }

    /// Keeps the repository of the tab at `ix`, about to close, for Reopen closed tab.
    fn remember_closed(&mut self, ix: usize, cx: &App) {
        let folder = self.tabs.get(ix).and_then(|t| t.read(cx).session_folder());
        if let Some(folder) = folder {
            self.closed.push(folder);
            let over = self.closed.len().saturating_sub(CLOSED_KEPT);
            self.closed.drain(..over);
        }
    }

    /// Opens the tab closed last in this window again. A folder deleted since is passed over.
    fn reopen_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(folder) = self.closed.pop() {
            if folder.is_dir() {
                self.add_tab(Some(folder), window, cx);
                return;
            }
        }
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

    /// The window title: the active tab's repository name.
    pub fn title(&self, cx: &App) -> String {
        self.tabs
            .get(self.active)
            .map(|t| t.read(cx).tab_title(cx))
            .unwrap_or_else(|| s::APP_NAME.to_string())
    }

    /// This window for the session file.
    pub fn session(&self, cx: &App) -> WindowSession {
        let mut active = 0;
        let mut tabs = Vec::new();
        for (i, t) in self.tabs.iter().enumerate() {
            if let Some(root) = t.read(cx).session_folder() {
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
        let this_window = window.window_handle();
        let others = app_state::other_windows(this_window, cx);
        let weak = cx.entity().downgrade();
        let mut tabs: Vec<AnyElement> = (0..self.tabs.len())
            .map(|ix| self.render_tab(ix, &weak, &others, cx).into_any_element())
            .collect();
        if let Some(at) = self.landing {
            let mark = crate::ui::size::landing_mark(div())
                .flex_none()
                .w(px(3.))
                .rounded_full()
                .bg(cx.theme().drag_border);
            tabs.insert(at.min(tabs.len()), mark.into_any_element());
        }
        let drawn = self.drawn.clone();
        drawn.borrow_mut().tabs = vec![Bounds::default(); self.tabs.len()];
        div()
            .id("tabs")
            .relative()
            .child(
                canvas(move |b, _, _| drawn.borrow_mut().bar = b, |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .map(crate::ui::size::tab_bar)
            .px_1()
            .gap_1()
            .overflow_hidden()
            .children(tabs)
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

    /// One tab in the tab bar: its title, close button, drag and drop, and menu.
    fn render_tab(
        &self,
        ix: usize,
        weak: &WeakEntity<Self>,
        others: &[(AnyWindowHandle, String)],
        cx: &mut Context<Self>,
    ) -> ContextMenu<Stateful<Div>> {
        let theme = cx.theme().clone();
        let t = &self.tabs[ix];
        let linked = t.read(cx).is_linked_worktree();
        let title: SharedString = t.read(cx).tab_title(cx).into();
        let (name, worktree) = t.read(cx).tab_names(cx);
        let tip = t
            .read(cx)
            .root()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| title.to_string());
        let has_repo = t.read(cx).root().is_some();
        let nearby = (ix + 1 < self.tabs.len(), !self.closed.is_empty());
        let mark = t.read(cx).tab_mark();
        let mut tip = tip;
        for line in mark
            .paused
            .map(String::from)
            .into_iter()
            .chain((mark.changed > 0).then(|| s::uncommitted_files(mark.changed)))
        {
            tip = format!("{tip}\n{line}");
        }
        let active = ix == self.active;
        let (w1, others) = (weak.clone(), others.to_vec());
        let id = t.entity_id();
        let held = self.drag.as_ref().is_some_and(|d| d.tab == id);
        let (drawn, holder) = (self.drawn.clone(), weak.clone());
        div()
            .id(("tab", ix))
            .relative()
            .child(
                canvas(
                    move |b, _, _| {
                        if let Some(t) = drawn.borrow_mut().tabs.get_mut(ix) {
                            *t = b;
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .when(held, |d| d.opacity(0.6))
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
            // A tab you are looking at says what is running in its own header bar.
            .map(|d| {
                if !active && t.read(cx).is_working() {
                    d.child(crate::ui::pattern::spinner(cx))
                } else {
                    d.children(tab_mark(ix, mark, &theme))
                }
            })
            .child(
                clip(("tab-title", ix), name)
                    .when(worktree.is_none(), |d| d.flex_1())
                    .when(!active, |d| d.text_color(theme.muted_foreground)),
            )
            .children(worktree.map(|w| {
                clip(("tab-worktree", ix), w)
                    .debug_selector(move || format!("tab-worktree-{ix}"))
                    .flex_1()
                    .text_sm()
                    .text_color(theme.muted_foreground)
            }))
            .tooltip(crate::ui::menus::tip(tip.clone()))
            // The press on × stops here, so it closes the tab without also starting the
            // tab's drag (maintainer, 2026-12-18).
            .child(
                div()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::ghost(("tab-close", ix), crate::ui::button::Size::Small)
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
            // The rest of the drag is followed by `drag::follow`.
            .on_drag(drag::DraggedTab(title), move |d, _, _, cx| {
                let title = d.0.clone();
                let _ = holder.update(cx, |this, cx| this.drag_started(id, title.clone(), cx));
                cx.new(|_| Ghost(title))
            })
            .context_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                tab_menu(menu, ix, &w1, &others, has_repo, nearby)
            }))
    }

    fn close_others(&mut self, keep: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kept) = self.tabs.get(keep).map(|t| t.entity_id()) else {
            return;
        };
        let others = self.tabs.iter().map(|t| t.entity_id());
        let others = others.filter(|id| *id != kept).collect();
        self.close_all(others, window, cx);
    }

    pub(super) fn close_right(&mut self, of: usize, window: &mut Window, cx: &mut Context<Self>) {
        let right = self.tabs.iter().skip(of + 1);
        let right = right.map(|t| t.entity_id()).collect();
        self.close_all(right, window, cx);
    }

    /// Closes the tabs `ids`. One with unsaved edits asks first, one at a time, then what runs in
    /// their terminals is asked about; Cancel leaves every tab open.
    fn close_all(&mut self, ids: Vec<EntityId>, window: &mut Window, cx: &mut Context<Self>) {
        let dirty = |t: &Entity<Tab>| ids.contains(&t.entity_id()) && t.read(cx).editor_dirty();
        if let Some(ix) = self.tabs.iter().position(dirty) {
            self.guarded(ix, true, window, cx, move |this, w, cx| {
                this.close_all(ids, w, cx)
            });
            return;
        }
        let closing = ids.clone();
        let close = move |this: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
            for id in &closing {
                if let Some(ix) = this.index_of(*id) {
                    this.remember_closed(ix, cx);
                    this.close_now(ix, w, cx);
                }
            }
        };
        if self.terminals_free(&ids, window, cx, close.clone()) {
            close(self, window, cx);
        }
    }
}

/// Closes `window`, everything in it having been asked about. Once the shell's own change is done:
/// saving the session reads every shell, and reading one while it changes ends the app.
fn close_window(window: &mut Window, cx: &mut Context<Shell>) {
    window.defer(cx, |window, cx| {
        app_state::window_closing(window.window_handle(), cx);
        window.remove_window();
    });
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
        let shell = cx.entity().downgrade();
        div()
            .id("shell")
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            // A folder (or a file in one) dropped from the system's file manager opens here.
            .drag_over::<ExternalPaths>(|d, _, _, cx| d.border_2().border_color(cx.theme().primary))
            .on_drop(cx.listener(|this, dropped: &ExternalPaths, w, cx| {
                this.open_dropped(dropped.paths().to_vec(), w, cx)
            }))
            .on_action(cx.listener(|this, _: &NewTab, w, cx| this.add_tab(None, w, cx)))
            .on_action(cx.listener(|this, _: &CloseTab, w, cx| {
                let ix = this.active;
                this.close(ix, w, cx)
            }))
            .on_action(cx.listener(|this, _: &ReopenTab, w, cx| this.reopen_closed(w, cx)))
            .on_action(cx.listener(|this, _: &NextTab, w, cx| this.step(1, w, cx)))
            .on_action(cx.listener(|this, _: &PrevTab, w, cx| this.step(-1, w, cx)))
            .on_action(cx.listener(|this, _: &MoveTabToNewWindow, w, cx| {
                let ix = this.active;
                this.move_to_new_window(ix, None, w, cx)
            }))
            .on_action(|_: &NewWindow, _, cx| app_state::open_window(WindowSession::default(), cx))
            .on_action(|_: &Quit, _, cx| cx.defer(app_state::quit))
            // Ctrl+wheel (Cmd on macOS) zooms, caught before any list scrolls.
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        drag::follow(shell, window);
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
            .child(div().id("shell-body").flex_1().min_h_0().children(body))
    }
}

/// A tab's right-click menu: close, close others, and move to a new or another window.
/// A tab's mark: a warning sign while an operation is paused there, else a dot for uncommitted
/// changes. What it means is in the tab's tooltip and in the mark's accessible name.
fn tab_mark(ix: usize, mark: TabMark, theme: &gpui_kit::component::Theme) -> Option<Stateful<Div>> {
    let (words, shape) = match mark {
        TabMark {
            paused: Some(words),
            ..
        } => (
            words.to_string(),
            crate::ui::icons::inline(crate::ui::icons::WARNING)
                .text_color(theme.warning)
                .into_any_element(),
        ),
        TabMark { changed: 0, .. } => return None,
        TabMark { changed, .. } => (
            s::uncommitted_files(changed),
            div()
                .size(px(crate::ui::layout::TAB_DOT))
                .rounded_full()
                .bg(theme.foreground)
                .into_any_element(),
        ),
    };
    Some(
        div()
            .id(("tab-mark", ix))
            .flex_none()
            .mr_1()
            .role(gpui_kit::accesskit::Role::Image)
            .aria_label(words)
            .child(shape),
    )
}

fn tab_menu(
    menu: PopupMenu,
    ix: usize,
    w1: &WeakEntity<Shell>,
    others: &[(AnyWindowHandle, String)],
    has_repo: bool,
    // Whether tabs stand to its right, and whether one closed can come back.
    (right, closed): (bool, bool),
) -> PopupMenu {
    let (a, b, c) = (w1.clone(), w1.clone(), w1.clone());
    let mut menu = menu
        .item(
            crate::ui::menus::item(s::CMD_CLOSE_TAB).on_click(move |_, w, cx| {
                let _ = a.update(cx, |t, cx| t.close(ix, w, cx));
            }),
        )
        .item(
            crate::ui::menus::item(s::TAB_CLOSE_OTHERS).on_click(move |_, w, cx| {
                let _ = b.update(cx, |t, cx| t.close_others(ix, w, cx));
            }),
        );
    if right {
        let w1 = w1.clone();
        menu = menu.item(
            crate::ui::menus::item(s::TAB_CLOSE_RIGHT).on_click(move |_, w, cx| {
                let _ = w1.update(cx, |t, cx| t.close_right(ix, w, cx));
            }),
        );
    }
    if closed {
        let w1 = w1.clone();
        menu = menu.item(
            crate::ui::menus::item(s::CMD_REOPEN_TAB).on_click(move |_, w, cx| {
                let _ = w1.update(cx, |t, cx| t.reopen_closed(w, cx));
            }),
        );
    }
    menu = menu
        .separator()
        .item(
            crate::ui::menus::item(s::TAB_MOVE_NEW_WINDOW).on_click(move |_, w, cx| {
                let _ = c.update(cx, |t, cx| t.move_to_new_window(ix, None, w, cx));
            }),
        );
    if has_repo {
        let d = w1.clone();
        menu = menu.item(
            crate::ui::menus::item(s::ALIAS_MENU).on_click(move |_, w, cx| {
                let _ = d.update(cx, |t, cx| {
                    t.activate(ix, w, cx);
                    t.tabs[ix].update(cx, |t, cx| t.ask_alias(w, cx));
                });
            }),
        );
    }
    for (h, name) in others {
        let (h, w2) = (*h, w1.clone());
        menu = menu.item(
            crate::ui::menus::item(crate::msg!("tab-move-to-name", name)).on_click(
                move |_, w, cx| {
                    let _ = w2.update(cx, |t, cx| t.move_to_window(ix, h, None, w, cx));
                },
            ),
        );
    }
    menu
}
