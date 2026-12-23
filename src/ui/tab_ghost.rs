//! The dragged tab's picture. GPUI draws a drag only inside the window it started in, so once
//! the pointer has left that window a small borderless window follows it instead (Windows only:
//! elsewhere there is no way to move a window from here, and the tab bar under the pointer still
//! shows where the tab would land).

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::ActiveTheme;
use gpui_kit::*;

use crate::ui::size::Radius as _;
use crate::ui::zoom::px;

/// The dragged tab as it looks on the way.
#[derive(Clone)]
pub(super) struct Ghost(pub SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_3()
            .py_1()
            .max_w(px(220.))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .radius_box()
            .bg(theme.secondary)
            .text_color(theme.foreground)
            .border_1()
            .border_color(theme.border)
            .text_sm()
            .child(self.0.clone())
    }
}

/// The little window following the pointer outside the app's windows.
pub(super) struct GhostWindow {
    at: Rc<Cell<(f32, f32)>>,
    handle: Rc<Cell<Option<AnyWindowHandle>>>,
    /// Let go before the window had opened: it closes as soon as it has.
    closed: Rc<Cell<bool>>,
}

impl GhostWindow {
    /// Opens it for the screen point `at`; `None` where windows cannot be moved.
    pub fn open(title: SharedString, at: (f32, f32), cx: &mut App) -> Option<Self> {
        if !cfg!(windows) {
            return None;
        }
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(at.0), px(at.1)),
                size(px(220.), px(30.)),
            ))),
            titlebar: None,
            focus: false,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            ..Default::default()
        };
        let at = Rc::new(Cell::new(at));
        let handle = Rc::new(Cell::new(None));
        let opening = gpui_kit::open_window(options, cx, move |_, cx| cx.new(|_| Ghost(title)));
        let closed = Rc::new(Cell::new(false));
        let (a, h, c) = (at.clone(), handle.clone(), closed.clone());
        cx.spawn(async move |cx| {
            if let Ok((window, _)) = opening.await {
                if c.get() {
                    let _ = window.update(cx, |_, w, _| w.remove_window());
                    return;
                }
                h.set(Some(window));
                cx.update(|cx| place(window, a.get(), cx));
            }
        })
        .detach();
        Some(Self { at, handle, closed })
    }

    pub fn follow(&self, at: (f32, f32), cx: &mut App) {
        self.at.set(at);
        if let Some(window) = self.handle.get() {
            place(window, at, cx);
        }
    }

    pub fn close(self, cx: &mut App) {
        self.closed.set(true);
        if let Some(window) = self.handle.get() {
            let _ = window.update(cx, |_, w, _| w.remove_window());
        }
    }
}

/// Moves `window` beside the screen point `at`, without taking the focus or changing its size.
#[cfg(windows)]
fn place(window: AnyWindowHandle, at: (f32, f32), cx: &mut App) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE, SetWindowPos,
    };
    /// Beside the pointer, never under it.
    const OFFSET: i32 = 14;
    let _ = window.update(cx, |_, w, _| {
        let Ok(handle) = HasWindowHandle::window_handle(w) else {
            return;
        };
        let RawWindowHandle::Win32(h) = handle.as_raw() else {
            return;
        };
        // SAFETY: the handle belongs to a window this update holds open, on its own thread.
        unsafe {
            SetWindowPos(
                h.hwnd.get() as _,
                HWND_TOPMOST,
                at.0 as i32 + OFFSET,
                at.1 as i32 + OFFSET,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    });
}

#[cfg(not(windows))]
fn place(_: AnyWindowHandle, _: (f32, f32), _: &mut App) {}
