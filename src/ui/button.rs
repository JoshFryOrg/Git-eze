//! The app's one set of buttons (rulebook `ui.md`, "Consistent by default"): a call site picks a
//! variant and a size here and never sizes a button itself (no gpui-kit `.small()`/`.xsmall()`,
//! no fixed height). Sizes are the `ui::size` tokens, in rems, so they follow the font size and
//! the zoom.
//!
//! - [`primary`]: the one main action of a panel, banner or dialog (Commit, Continue, Save).
//! - [`secondary`]: every other labelled action (Cancel, Skip, Details).
//! - [`ghost`]: a borderless button, usually icon-only (close a tab, fold the panel, refresh).
//! - [`danger`]: a destructive action, shown where it is needed (Delete, Clear).
//! - [`toolbar`]: the main toolbar's soft pill with an icon over a short label, plain or split
//!   with a caret menu (`ui::toolbar::ToolbarButton`).

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _, DropdownButton};
use gpui_kit::{ElementId, SharedString, Styled as _, rems};

pub use crate::ui::toolbar::ToolbarButton;

/// A button's size: [`Size::Small`] for list headers, rows, chips and banners; [`Size::Regular`]
/// for a dialog's footer, a page and the commit box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Small,
    Regular,
}

impl Size {
    fn apply(self, b: Button) -> Button {
        match self {
            Size::Small => crate::ui::size::small(b),
            Size::Regular => crate::ui::size::regular(b),
        }
    }
}

/// A button's variant, for a call site that picks one at run time (a hunk's Discard is
/// [`Kind::Danger`], its Stage [`Kind::Secondary`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Secondary,
    Danger,
}

/// A button of `kind` and `size`.
pub fn new(id: impl Into<ElementId>, kind: Kind, size: Size) -> Button {
    match kind {
        Kind::Primary => primary(id, size),
        Kind::Secondary => secondary(id, size),
        Kind::Danger => danger(id, size),
    }
}

/// One option of a group where one is chosen (Path / Tree, Unified / Split, a search's
/// match-case): the chosen one is primary, the rest secondary.
pub fn choice(id: impl Into<ElementId>, chosen: bool, size: Size) -> Button {
    new(
        id,
        if chosen {
            Kind::Primary
        } else {
            Kind::Secondary
        },
        size,
    )
}

/// The main action.
pub fn primary(id: impl Into<ElementId>, size: Size) -> Button {
    size.apply(Button::new(id).primary())
}

/// Any other labelled action: the bordered default look.
pub fn secondary(id: impl Into<ElementId>, size: Size) -> Button {
    size.apply(Button::new(id))
}

/// A destructive action.
pub fn danger(id: impl Into<ElementId>, size: Size) -> Button {
    size.apply(Button::new(id).danger())
}

/// A borderless button. Icon-only ones stay square: the width follows the height.
pub fn ghost(id: impl Into<ElementId>, size: Size) -> Button {
    let b = Button::new(id).ghost();
    match size {
        Size::Small => b.h_auto().min_h(rems(1.6)).min_w(rems(1.6)).p(rems(0.3)),
        Size::Regular => b.h_auto().min_h(rems(2.25)).min_w(rems(2.25)).p(rems(0.5)),
    }
}

/// A button with a caret that opens a menu, beside the main toolbar (the Checks button, a
/// rebase row's action). Give it a [`secondary`] of the same size through `.button(..)`.
pub fn split(id: impl Into<ElementId>, size: Size) -> DropdownButton {
    let b = DropdownButton::new(id);
    match size {
        Size::Small => b.small(),
        Size::Regular => b,
    }
}

/// The main toolbar's button (see `ui::toolbar`).
pub fn toolbar(
    id: impl Into<ElementId>,
    icon: gpui_kit::assets::IconName,
    label: impl Into<SharedString>,
    narrow: bool,
) -> ToolbarButton {
    ToolbarButton::new(id, icon, label, narrow)
}
