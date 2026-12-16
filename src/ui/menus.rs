//! Every right-click menu and dropdown uses the whole window height before it scrolls
//! (maintainer, 2026-12-15): gpui-kit caps a menu at half the window by default.

use std::cell::RefCell;

use crate::ui::zoom::px;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    AnyView, App, AppContext as _, Context, EmptyView, Focusable as _, SharedString, Styled as _,
    WeakEntity, Window,
};

thread_local! {
    /// Every menu built through [`full`] that may still be on screen (UI thread only).
    static MENUS: RefCell<Vec<WeakEntity<PopupMenu>>> = const { RefCell::new(Vec::new()) };
}

/// The gap kept between a menu and the window's top and bottom edges.
const EDGE: f32 = 16.;

/// Wraps a menu builder so the menu may be as tall as the window, scrolling (with a visible
/// scrollbar) only when even that is not enough.
pub fn full(
    f: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, window, cx| {
        let me = cx.weak_entity();
        MENUS.with(|m| {
            let mut m = m.borrow_mut();
            m.retain(|w| w.upgrade().is_some());
            m.push(me);
        });
        let height = window.viewport_size().height - px(EDGE);
        f(menu.scrollable(true).max_h(height), window, cx)
    }
}

/// Whether a right-click menu or dropdown is open in `window`: it holds the focus while open.
pub fn any_open(window: &Window, cx: &App) -> bool {
    MENUS.with(|m| {
        m.borrow()
            .iter()
            .filter_map(|w| w.upgrade())
            .any(|menu| menu.read(cx).focus_handle(cx).contains_focused(window, cx))
    })
}

/// The widest a tooltip grows before its text wraps.
const TIP_MAX_W: f32 = 480.;

/// A hover tooltip that stays hidden while a menu is open, so a row's tooltip never draws over
/// the menu opened from it (audit item 11). Every tooltip we build ourselves goes through here;
/// gpui-kit buttons' own tooltips sit under the menu that their press opens.
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text: SharedString = text.into();
    move |window, cx| {
        if any_open(window, cx) {
            cx.new(|_| EmptyView).into()
        } else {
            // A long tip (a full path) wraps instead of running off the window's edge.
            Tooltip::new(text.clone())
                .max_w(px(TIP_MAX_W))
                .build(window, cx)
        }
    }
}

/// A right-click menu item: its words and the icon `ui::icons::for_menu` gives them, so every
/// item has one (maintainer, 2026-12-16).
pub fn item(label: impl Into<SharedString>) -> PopupMenuItem {
    let label: SharedString = label.into();
    let icon = crate::ui::icons::for_menu(&label);
    PopupMenuItem::new(label).icon(icon)
}

/// A submenu of related actions (Reset, Compare, Copy, Tag, Patch, Rebase, Bisect) with its icon.
pub fn sub(
    menu: PopupMenu,
    label: &'static str,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    f: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
) -> PopupMenu {
    let icon = crate::ui::icons::menu_icon(label);
    menu.submenu_with_icon(Some(icon), label, window, cx, f)
}
