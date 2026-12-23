//! One way to draw each recurring pattern (rulebook `ui.md`, "Consistent by default"): a banner,
//! a heading, the empty, loading and error states, a dialog's footer, and badges. A view builds
//! these through here, then adds its own children; a second way to draw one is folded into the
//! first. Buttons are `ui::button`, icons `ui::icons`, sizes `ui::size`.
//!
//! A round badge (a remote's initial, an author's initials) is `ui::labels::circle_badge`.
//!
//! Section headers: a collapsible left panel section is `Tab::section_header` (chevron,
//! icon, title, count); a heading inside a page or dialog is [`heading`]. Both are written in
//! sentence case ("Pull requests (2)"), never capitals.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// What a banner is about: its tint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Something running, or a state worth knowing (a folder view, a bare repository).
    Info,
    /// Something waiting on the user (an operation in progress, LFS not set up).
    Warning,
    /// Something that failed (a git error, a failed hook).
    Danger,
}

/// A banner across the top of the panes: a tinted strip with its text first and its buttons
/// (small) after. Children are centred on the line; a banner with a tall scrolling text calls
/// `.items_start()`.
pub fn banner(tone: Tone, cx: &App) -> Div {
    let theme = cx.theme();
    let tint = match tone {
        Tone::Info => theme.info,
        Tone::Warning => theme.warning,
        Tone::Danger => theme.danger,
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_1()
        .bg(tint.opacity(0.15))
}

/// A heading over a group inside a page or dialog (a Settings group, "Danger zone").
pub fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .pt_3()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

/// The empty state of a pane or list: one quiet line ("No pull requests", "No differences").
pub fn empty(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .px_3()
        .py_2()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// A small quiet note under a left panel section ("No pull requests", "Loading…"). Takes the
/// theme rather than the app, so a closure that cannot borrow the app can still draw it.
pub fn note(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    theme: &gpui_kit::component::Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .px_2()
        .text_xs()
        .text_color(theme.muted_foreground)
        .child(text.into())
}

/// A whole pane that is waiting for its first read (a repository opening): a spinner and a
/// line in the middle, so it is plain something is happening (a small "Loading…" in a corner
/// was easy to miss, 2026-12-17).
pub fn waiting(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .text_color(cx.theme().muted_foreground)
        .child(gpui_kit::component::spinner::Spinner::new().color(cx.theme().primary))
        .child(text.into())
}

/// The one small spinner: something is running or loading here.
pub fn spinner(cx: &App) -> gpui_kit::component::spinner::Spinner {
    gpui_kit::component::spinner::Spinner::new()
        .small()
        .color(cx.theme().primary)
}

/// The same on a filled background, in its text colour, at a label's size.
pub fn spinner_in(color: Hsla) -> gpui_kit::component::spinner::Spinner {
    gpui_kit::component::spinner::Spinner::new()
        .xsmall()
        .color(color)
}

/// The loading state: an animated spinner in the empty state's place, never a bare "Loading…"
/// (maintainer, 2026-12-18). A more precise word ("Loading more commits…") stays beside it; the
/// generic one is left out, since the spinner already says it.
pub fn loading(text: impl Into<SharedString>, cx: &App) -> Div {
    let text: SharedString = text.into();
    div()
        .px_3()
        .py_2()
        .flex()
        .items_center()
        .gap_2()
        .text_color(cx.theme().muted_foreground)
        .child(spinner(cx))
        .when(text.as_ref() != crate::ui::strings::LOADING, |d| {
            d.child(text)
        })
}

/// The error state of a pane or list: the empty state's place, in the danger colour.
pub fn error(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .px_3()
        .py_2()
        .text_color(cx.theme().danger)
        .child(text.into())
}

/// A dialog's footer: its buttons on the right, Cancel (secondary) first and the main action
/// (primary) last, regular size.
pub fn dialog_footer() -> Div {
    div()
        .flex()
        .items_center()
        .justify_end()
        .w_full()
        .gap(rems(0.5))
}

/// A small bordered badge beside a row's text (a pull request's number and checks).
pub fn badge(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .gap_1()
        .px_1()
        .rounded_sm()
        .border_1()
        .border_color(cx.theme().border)
        .text_xs()
}
