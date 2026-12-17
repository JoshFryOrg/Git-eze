//! Every pop-up behaves like a dialog (maintainer, 2026-12-16): it dims the rest of the window,
//! closes on a click outside and on Escape, and puts the keyboard in its first field when it
//! opens, so Enter works without a click. Two shapes, one place:
//!
//! - [`ask`]: a dialog with a title, a body, Cancel and one main button (every confirmation and
//!   text prompt). Built on gpui-kit's `Dialog`, whose backdrop closes it; the kit's
//!   `AlertDialog` never closes from a backdrop press, so it is not used for these.
//! - [`backdrop`]: the dimmed layer under a floating panel drawn by a view itself (the command
//!   palette and its switchers, the shortcut sheet), covering the whole window.

use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::button::{self, Size};
use crate::ui::strings as s;

/// The look of a dialog's main button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Main {
    /// A safe action, or a preview before one.
    Primary,
    /// A destructive action.
    Danger,
}

/// What [`ask`] shows: its title, the main button's words and look.
pub struct Ask {
    pub title: SharedString,
    pub ok: SharedString,
    pub main: Main,
}

type Body = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
type Then = Rc<dyn Fn(&mut Window, &mut App)>;
type Check = Rc<dyn Fn(&App) -> Option<SharedString>>;

/// Opens a dialog: `body` is drawn every frame (so it may read state), `on_ok` runs on the main
/// button or Enter after the dialog closes; Cancel, Escape and a click outside close it.
/// `focus` is the field that gets the keyboard (else the dialog itself, so Enter confirms).
pub fn ask(
    window: &mut Window,
    cx: &mut App,
    what: Ask,
    body: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    focus: Option<FocusHandle>,
    on_ok: impl Fn(&mut Window, &mut App) + 'static,
) {
    ask_checked(window, cx, what, body, focus, |_| None, on_ok);
}

/// [`ask`] whose main button can be refused: while `blocked` returns a reason, the button is
/// disabled with the reason as its tooltip and under the body, and Enter does nothing.
pub fn ask_checked(
    window: &mut Window,
    cx: &mut App,
    what: Ask,
    body: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    focus: Option<FocusHandle>,
    blocked: impl Fn(&App) -> Option<SharedString> + 'static,
    on_ok: impl Fn(&mut Window, &mut App) + 'static,
) {
    let body: Body = Rc::new(body);
    let on_ok: Then = Rc::new(on_ok);
    let blocked: Check = Rc::new(blocked);
    let Ask { title, ok, main } = what;
    window.open_dialog(cx, move |dialog, window, cx| {
        let (ok_click, ok_enter) = (on_ok.clone(), on_ok.clone());
        let why = blocked(cx);
        let enter_blocked = blocked.clone();
        let footer = crate::ui::pattern::dialog_footer()
            .child(
                button::secondary("ask-cancel", Size::Regular)
                    .label(s::CANCEL)
                    .on_click(|_, w, cx| w.close_dialog(cx)),
            )
            .child(
                match main {
                    Main::Primary => button::primary("ask-ok", Size::Regular),
                    Main::Danger => button::danger("ask-ok", Size::Regular),
                }
                .label(ok.clone())
                .disabled(why.is_some())
                .when_some(why.clone(), |b, why| b.tooltip(why))
                .on_click(move |_, w, cx| {
                    // Closed first: `on_ok` may open the next dialog (a second confirmation).
                    w.close_dialog(cx);
                    ok_click(w, cx);
                }),
            );
        dialog
            .title(title.clone())
            .overlay(true)
            .overlay_closable(true)
            .keyboard(true)
            .child(body(window, cx))
            .when_some(why, |d, why| {
                d.child(
                    div()
                        .id("ask-why")
                        .mt_2()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(why),
                )
            })
            .on_ok(move |_, w, cx| {
                if enter_blocked(cx).is_some() {
                    return false;
                }
                // After the dialog has closed: on_ok may open the next dialog.
                let ok_enter = ok_enter.clone();
                w.defer(cx, move |w, cx| ok_enter(w, cx));
                true
            })
            .footer(footer)
    });
    if let Some(f) = focus {
        window.focus(&f, cx);
    }
}

/// A plain description line for [`ask`]'s body.
pub fn text(t: impl Into<SharedString>) -> AnyElement {
    div().text_sm().child(t.into()).into_any_element()
}

/// The dimmed layer over the whole window under a floating panel: a click on it runs `close`.
/// The panel is its child, placed `top` from the window's top and centred; a press inside the
/// panel does not reach the layer. Draw it inside `deferred(..)` so it paints above the views.
pub fn backdrop(
    id: impl Into<ElementId>,
    window: &Window,
    cx: &App,
    top: Pixels,
    panel: impl IntoElement,
    close: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let size = window.viewport_size();
    anchored().position(Point::default()).child(
        div()
            .id(id)
            .w(size.width)
            .h(size.height)
            .bg(cx.theme().overlay)
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, w, cx| close(w, cx))
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .flex()
            .justify_center()
            // The panel keeps its own height: stretched, its wrapper would cover the whole column
            // below it and swallow a click there, so the picker would not close.
            .items_start()
            .pt(top)
            .child(
                div()
                    .id("backdrop-panel")
                    .max_w_full()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(panel),
            ),
    )
}
