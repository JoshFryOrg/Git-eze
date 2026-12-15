//! Every right-click menu and dropdown uses the whole window height before it scrolls
//! (maintainer, 2026-12-15): gpui-kit caps a menu at half the window by default.

use crate::ui::zoom::px;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::{Context, Window};

/// The gap kept between a menu and the window's top and bottom edges.
const EDGE: f32 = 16.;

/// Wraps a menu builder so the menu may be as tall as the window, scrolling (with a visible
/// scrollbar) only when even that is not enough.
pub fn full(
    f: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, window, cx| {
        let height = window.viewport_size().height - px(EDGE);
        f(menu.scrollable(true).max_h(height), window, cx)
    }
}
