//! Dragging a tab as in a browser: along its tab bar (the others make room at once), onto another
//! window's tab bar (a mark shows where it lands), or anywhere else, where it gets a window of
//! its own. The window a drag starts in keeps the mouse until release, wherever the pointer
//! goes, so that window follows the whole drag and works in screen coordinates
//! (`app::tab_drag`).

use super::*;

/// A tab being dragged, for GPUI (which only needs a value and a picture).
#[derive(Clone)]
pub(super) struct DraggedTab(pub SharedString);

/// The drag under way, held by the window it started in.
pub(super) struct Drag {
    pub tab: EntityId,
    title: SharedString,
    /// Its picture outside the window, once the pointer has left it.
    ghost: Option<GhostWindow>,
    /// Escape lets the tab go where it was, whatever has the focus.
    _escape: Subscription,
}

/// Where the tab bar and its tabs were last drawn, for finding a dragged tab's place.
#[derive(Clone, Default)]
pub(super) struct Drawn {
    pub bar: Bounds<Pixels>,
    pub tabs: Vec<Bounds<Pixels>>,
}

/// Where the pointer holds a tab that has just been given its own window, from that window's
/// corner: past the app icon, inside the tab.
const TAB_GRIP: (f32, f32) = (90., 18.);

/// Told once a moved tab has landed.
pub type Landed = Box<dyn FnOnce(&mut App)>;

impl Shell {
    /// Moves a tab into a new window, with the tab under the screen point `at` when it was
    /// dragged there.
    pub(crate) fn move_to_new_window(
        &mut self,
        ix: usize,
        at: Option<(f32, f32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let k = screen_scale(window);
        let bounds = at.map(|(x, y)| {
            let own = self
                .bounds
                .unwrap_or_else(|| app_state::session_bounds(window.bounds()));
            crate::app::session::Bounds {
                x: x / k - TAB_GRIP.0,
                y: y / k - TAB_GRIP.1,
                ..own
            }
        });
        self.move_out(ix, window, cx, move |moved, landed, cx| {
            app_state::open_window_with(moved, bounds, landed, cx)
        });
    }

    /// Moves a tab to the window `target`, at place `slot` among its tabs (last when `None`).
    pub(crate) fn move_to_window(
        &mut self,
        ix: usize,
        target: AnyWindowHandle,
        slot: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_out(ix, window, cx, move |moved, landed, cx| {
            app_state::move_tab_to(target, moved, slot.unwrap_or(usize::MAX), cx);
            landed(cx);
        });
    }

    /// Takes the tab at `ix` out, with what is typed and shown in it, and hands it to `to`. A
    /// window left without tabs closes once the tab has landed.
    fn move_out(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
        to: impl FnOnce(Moved, Landed, &mut App) + 'static,
    ) {
        let Some(id) = self.tabs.get(ix).map(|t| t.entity_id()) else {
            return;
        };
        self.guarded(ix, true, window, cx, move |this, window, cx| {
            let Some(ix) = this.index_of(id) else {
                return;
            };
            let moved = this.tabs[ix].update(cx, |t, cx| t.hand_over(cx));
            let empty = this.tabs.len() == 1;
            if empty {
                this.tabs.clear();
            } else {
                this.close_now(ix, window, cx);
            }
            let handle = window.window_handle();
            let landed: Landed = Box::new(move |cx| {
                if empty {
                    app_state::window_closing(handle, cx);
                    let _ = handle.update(cx, |_, w, _| w.remove_window());
                }
            });
            cx.defer(move |cx| to(moved, landed, cx));
        });
    }

    /// Adds a tab moved from another window at place `at`, showing what it showed there.
    pub(super) fn push_moved(
        &mut self,
        moved: Moved,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.push_tab(None, window, cx);
        let tab = self.tabs.pop().expect("just pushed");
        tab.update(cx, |t, cx| t.receive(moved, window, cx));
        let at = at.min(self.tabs.len());
        self.tabs.insert(at, tab);
        self.active = at;
    }

    /// Takes in a tab moved from another window and brings it forward.
    pub fn take_in(
        &mut self,
        moved: Moved,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.push_moved(moved, at, window, cx);
        self.landing = None;
        self.focus_active(window, cx);
        cx.defer(app_state::save_session);
        cx.notify();
    }

    /// This window and its tab bar on the screen.
    pub fn place(&self, id: AnyWindowHandle, window: &Window) -> Place<AnyWindowHandle> {
        let (x, y) = to_screen(window, Point::default());
        let k = screen_scale(window);
        let view = window.viewport_size();
        let (w, h) = (f32::from(view.width) * k, f32::from(view.height) * k);
        // The whole width of the window bar takes a tab, not only the part with tabs in it.
        let bar = f32::from(self.drawn.borrow().bar.bottom()) * k;
        Place {
            id,
            whole: Rect { x, y, w, h },
            bar: Rect { x, y, w, h: bar },
        }
    }

    /// The place among the tabs for one held at `x` (window coordinates); `without` is left out.
    fn slot_at(&self, x: Pixels, without: Option<usize>) -> usize {
        let drawn = self.drawn.borrow();
        let mids: Vec<f32> = drawn
            .tabs
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != without)
            .map(|(_, b)| f32::from(b.center().x))
            .collect();
        tab_drag::slot(&mids, f32::from(x))
    }

    /// Shows where a tab dragged from another window would land; `None` when it has moved on.
    pub fn show_landing(&mut self, x: Option<Pixels>, cx: &mut Context<Self>) -> Option<usize> {
        let slot = x.map(|x| self.slot_at(x, None));
        if self.landing != slot {
            self.landing = slot;
            cx.notify();
        }
        slot
    }

    /// A tab is picked up.
    pub(super) fn drag_started(
        &mut self,
        tab: EntityId,
        title: SharedString,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        let _escape = cx.intercept_keystrokes(move |e, window, cx| {
            if e.keystroke.key == "escape" {
                let _ = weak.update(cx, |this, cx| this.drag_ended(window, cx));
                cx.stop_propagation();
            }
        });
        self.drag = Some(Drag {
            tab,
            title,
            ghost: None,
            _escape,
        });
        cx.notify();
    }

    /// What the held tab is over, with the pointer at `at` in this window's coordinates.
    fn drag_target(
        &self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Target<AnyWindowHandle> {
        let own = self.place(window.window_handle(), window);
        let (x, y) = to_screen(window, at);
        let places = app_state::places(own, self.front, cx);
        tab_drag::target(own.id, &places, x, y)
    }

    /// The pointer moved with a tab held.
    fn drag_moved(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.drag.as_ref().and_then(|d| self.index_of(d.tab)) else {
            return;
        };
        let own = window.window_handle();
        let screen = to_screen(window, at);
        let target = self.drag_target(at, window, cx);
        if target == Target::Bar(own) {
            let slot = self.slot_at(at.x, Some(ix));
            self.reorder(ix, slot, cx);
        }
        app_state::show_landing(own, target, screen, cx);
        let inside = Bounds::new(Point::default(), window.viewport_size()).contains(&at);
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        match (inside, drag.ghost.take()) {
            (true, Some(g)) => g.close(cx),
            (true, None) => {}
            (false, Some(g)) => {
                g.follow(screen, cx);
                drag.ghost = Some(g);
            }
            (false, None) => drag.ghost = GhostWindow::open(drag.title.clone(), screen, cx),
        }
    }

    /// The tab was let go: it stays, joins the window under the pointer, or gets its own.
    fn drag_dropped(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let own = window.window_handle();
        let target = self.drag_target(at, window, cx);
        let screen = to_screen(window, at);
        let slot = app_state::show_landing(own, target, screen, cx);
        let ix = self.drag.as_ref().and_then(|d| self.index_of(d.tab));
        self.drag_ended(window, cx);
        let Some(ix) = ix else {
            return;
        };
        let inside = Bounds::new(Point::default(), window.viewport_size()).contains(&at);
        match target {
            Target::Bar(w) if w == own => {}
            Target::Bar(w) => self.move_to_window(ix, w, slot, window, cx),
            // A window's only tab let go over that window has nowhere new to go.
            Target::Out if self.tabs.len() == 1 && inside => {}
            Target::Out => self.move_to_new_window(ix, Some(screen), window, cx),
        }
    }

    /// Ends the drag, moving nothing.
    fn drag_ended(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if let Some(g) = drag.ghost {
            g.close(cx);
        }
        app_state::show_landing(window.window_handle(), Target::Out, (0., 0.), cx);
        cx.stop_active_drag(window);
        cx.notify();
    }
}

/// Screen units per logical pixel of `window`. macOS measures its screens in points, the same in
/// every window; elsewhere a screen is pixels, and windows on two screens may differ in scale.
fn screen_scale(window: &Window) -> f32 {
    if cfg!(target_os = "macos") {
        1.
    } else {
        window.scale_factor()
    }
}

/// A point of `window` on the screen.
fn to_screen(window: &Window, at: Point<Pixels>) -> (f32, f32) {
    let (o, k) = (window.bounds().origin, screen_scale(window));
    (f32::from(o.x + at.x) * k, f32::from(o.y + at.y) * k)
}

/// A screen point in `window`'s own coordinates.
pub(crate) fn from_screen(window: &Window, at: (f32, f32)) -> Point<Pixels> {
    let (o, k) = (window.bounds().origin, screen_scale(window));
    point(gpui_kit::px(at.0 / k) - o.x, gpui_kit::px(at.1 / k) - o.y)
}

/// Follows a held tab: its moves and its release.
pub(super) fn follow(shell: WeakEntity<Shell>, window: &mut Window) {
    let holds = |shell: &WeakEntity<Shell>, cx: &App| {
        shell.upgrade().is_some_and(|s| s.read(cx).drag.is_some())
    };
    let s = shell.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && holds(&s, cx) {
            let _ = s.update(cx, |this, cx| {
                // GPUI starts a drag on any move after a press whose release it missed, so a
                // move with the button up ends it.
                if e.pressed_button == Some(MouseButton::Left) && cx.has_active_drag() {
                    this.drag_moved(e.position, window, cx)
                } else {
                    this.drag_ended(window, cx)
                }
            });
        }
    });
    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && e.button == MouseButton::Left && holds(&shell, cx) {
            let _ = shell.update(cx, |this, cx| this.drag_dropped(e.position, window, cx));
        }
    });
}
