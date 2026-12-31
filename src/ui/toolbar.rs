//! The main toolbar's one button (maintainer, 2026-12-15): borderless, icon above a short label,
//! a rounded hover and pressed background, the pointer cursor, dimmed with no hover when
//! disabled. An action with a menu shows a caret beside its icon inside the same item: the icon
//! or label runs the default action, the caret (or a right-click) opens the menu. Below the
//! narrow breakpoint the label goes and the tooltip carries it.
//!
//! Built from plain elements rather than gpui-kit's `Button`, which resets the cursor after the
//! caller's styles (`issues/gpui-kit-button-cursor.md`).

use std::rc::Rc;

use crate::ui::zoom::px;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, Theme};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type MenuFn = Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

/// The height of every toolbar item with its label, and without.
pub const HEIGHT: f32 = 44.;
pub const HEIGHT_NARROW: f32 = 30.;

/// The height of the bar the toolbar sits in, with labels and without.
pub fn bar_height(narrow: bool) -> f32 {
    if narrow { 40. } else { 54. }
}

#[derive(IntoElement)]
pub struct ToolbarButton {
    id: ElementId,
    icon: IconName,
    label: SharedString,
    tip: SharedString,
    narrow: bool,
    disabled: bool,
    selected: bool,
    on_click: Option<OnClick>,
    menu: Option<MenuFn>,
    menu_tip: SharedString,
    count: Option<SharedString>,
    warn: bool,
    running: bool,
}

impl ToolbarButton {
    pub fn new(
        id: impl Into<ElementId>,
        icon: IconName,
        label: impl Into<SharedString>,
        narrow: bool,
    ) -> Self {
        let label = label.into();
        Self {
            id: id.into(),
            icon,
            tip: label.clone(),
            label,
            narrow,
            disabled: false,
            selected: false,
            on_click: None,
            menu: None,
            menu_tip: SharedString::from(crate::ui::strings::TOOLBAR_OPTIONS),
            count: None,
            warn: false,
            running: false,
        }
    }

    /// A warning mark beside the icon; the tooltip says what about.
    pub fn warn(mut self, on: bool) -> Self {
        self.warn = on;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The tooltip, when it should say more than the label.
    pub fn tooltip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = tip.into();
        self
    }

    /// Shown as on (the command log while it is open).
    pub fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    /// A small count beside the icon ("↑2" on Push): what the action would move.
    pub fn count(mut self, count: Option<String>) -> Self {
        self.count = count.map(SharedString::from);
        self
    }

    /// What it started is running: a spinner in the icon's place, and it is not dimmed.
    pub fn running(mut self, running: bool) -> Self {
        self.running = running;
        self
    }

    /// The caret's tooltip ("Pull options…").
    pub fn menu_tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.menu_tip = tip.into();
        self
    }

    /// The menu behind the caret and a right-click.
    pub fn menu(
        mut self,
        f: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> Self {
        self.menu = Some(Rc::new(f));
        self
    }
}

/// The action's icon, with its count beside it when there is one ("↑2" on Push).
fn icon_and_count(icon: AnyElement, count: Option<SharedString>, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap_0p5()
        .child(icon)
        .when_some(count, |d, n| {
            d.child(
                div()
                    .text_size(px(10.))
                    .line_height(px(12.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.primary)
                    .child(n),
            )
        })
}

impl RenderOnce for ToolbarButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        // Tab reaches the main part on its own; Enter or Space presses it (GPUI sends a keyboard
        // click to a focused element with a click handler), and focus draws a ring.
        let focus = window
            .use_keyed_state(
                SharedString::from(format!("{:?}-focus", self.id)),
                cx,
                |_, cx| cx.focus_handle().tab_stop(true),
            )
            .read(cx)
            .clone();
        let focused = focus.is_focused(window);
        let enabled = !self.disabled;
        let icon = if self.running {
            crate::ui::pattern::spinner(cx).into_any_element()
        } else {
            crate::ui::icons::toolbar(self.icon).into_any_element()
        };
        let tip = self.tip.clone();
        let height = px(if self.narrow { HEIGHT_NARROW } else { HEIGHT });
        // At rest every action wears a faint surface so it reads as a button; hover and press
        // strengthen it.
        let rest = theme.secondary;
        let main = div()
            .id(self.id.clone())
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .h(height)
            .min_w(px(40.))
            .px_1p5()
            .text_color(theme.foreground)
            .relative()
            .when(self.selected, |d| d.bg(theme.list_active))
            .when(enabled, |d| d.track_focus(&focus))
            .when(focused, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_md()
                        .border_2()
                        .border_color(theme.ring),
                )
            })
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(theme.secondary_hover))
                    .active(|s| s.bg(theme.secondary_active))
            })
            // A tooltip only when it tells the user something the button does not already show:
            // the label in a narrow window (where it is hidden), or more than the label
            // (maintainer, 2026-12-17: "why does a button with text have a tooltip").
            .when(self.narrow || tip != self.label, |d| {
                d.tooltip(crate::ui::menus::tip(tip.clone()))
            })
            .child(
                icon_and_count(icon, self.count.clone(), &theme).when(self.warn, |d| {
                    d.child(
                        crate::ui::icons::inline(crate::ui::icons::WARNING)
                            .text_color(theme.warning),
                    )
                }),
            )
            .when(!self.narrow, |d| {
                d.child(
                    div()
                        .text_size(px(10.))
                        .line_height(px(12.))
                        .child(self.label.clone()),
                )
            })
            .when_some(self.on_click.clone().filter(|_| enabled), |d, f| {
                d.on_click(move |e, w, cx| f(e, w, cx))
            });
        let pill = div()
            .flex_none()
            .flex()
            .items_stretch()
            .h(height)
            .rounded_md()
            .overflow_hidden()
            .bg(rest)
            .when(!enabled && !self.running, |d| d.opacity(0.45));
        match self.menu {
            None => pill.child(main).into_any_element(),
            Some(menu) => {
                // A split action: the main part, a thin divider, and a narrower caret part at
                // full height, each with its own hover and tooltip.
                let caret_id = SharedString::from(format!("{:?}-caret", self.id));
                let caret_tip = self.menu_tip.clone();
                let m2 = menu.clone();
                let caret = Button::new(caret_id)
                    .ghost()
                    .xsmall()
                    .icon(crate::ui::icons::MENU_CARET)
                    .h(height)
                    .w(px(18.))
                    .rounded_none()
                    .tooltip(caret_tip)
                    .disabled(!enabled)
                    .dropdown_menu(move |m, w, cx| menu(m, w, cx));
                let pill = pill
                    .child(main)
                    .child(div().w(px(1.)).my_2().bg(theme.border))
                    // Its own hover, as strong as the main part's (the ghost button's is faint).
                    .child(
                        div()
                            .id(SharedString::from(format!("{:?}-caret-box", self.id)))
                            .h_full()
                            .when(enabled, |d| {
                                d.hover(|s| s.bg(theme.secondary_hover))
                                    .active(|s| s.bg(theme.secondary_active))
                            })
                            .child(crate::ui::toolbar::pointer(caret, enabled).h_full()),
                    )
                    .id(SharedString::from(format!("{:?}-pill", self.id)));
                if enabled {
                    pill.context_menu(crate::ui::menus::full(move |m, w, cx| m2(m, w, cx)))
                        .into_any_element()
                } else {
                    pill.into_any_element()
                }
            }
        }
    }
}

/// A thin vertical rule between toolbar groups.
pub fn separator(cx: &App) -> Div {
    div()
        .flex_none()
        .w(px(1.))
        .h_6()
        .mx_1()
        .bg(cx.theme().border)
}

/// Gives a gpui-kit `Button` the pointer cursor: gpui-kit sets the default cursor on its root
/// after the caller's styles, so a transparent layer above it (whose hitbox does not block the
/// button's clicks) carries the pointer instead. Disabled buttons keep the default cursor.
pub fn pointer(button: impl IntoElement, enabled: bool) -> Div {
    div().relative().flex().child(button).when(enabled, |d| {
        d.child(div().absolute().inset_0().cursor_pointer())
    })
}
