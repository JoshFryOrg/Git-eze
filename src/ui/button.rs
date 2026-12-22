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

/// A button's variant, for a call site that picks one at run time ([`choice`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Secondary,
}

/// A button of `kind` and `size`.
pub fn new(id: impl Into<ElementId>, kind: Kind, size: Size) -> Button {
    match kind {
        Kind::Primary => primary(id, size),
        Kind::Secondary => secondary(id, size),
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

/// A small button shown inside a list row or a line of text (a hover Stage, a Put back): held to
/// the row's own least height, `layout::ROW_BUTTON_H`, so it never makes the row taller.
pub fn in_row<B: gpui_kit::Styled>(b: B) -> B {
    b.h(gpui_kit::rems(crate::ui::layout::ROW_BUTTON_H)).py_0()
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
/// rebase row's action). Give it a [`split_part`] through `.button(..)`, never a [`secondary`]:
/// the kit sizes the caret half itself, so the main half must take the kit's size too or the
/// two halves differ in height.
pub fn split(id: impl Into<ElementId>, size: Size) -> DropdownButton {
    let b = DropdownButton::new(id);
    match size {
        Size::Small => b.small(),
        Size::Regular => b,
    }
}

/// The main half of a [`split`] button. Sized by the split (the kit's size for both halves),
/// so it carries no size of its own.
pub fn split_part(id: impl Into<ElementId>) -> Button {
    Button::new(id)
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

/// An on/off setting: gpui-kit's switch, sized with the zoom (its own sizes are fixed). The one
/// switch of the app; a setting never uses a full-width On/Off button or a checkbox for this.
pub fn switch(id: impl Into<ElementId>, on: bool) -> gpui_kit::component::switch::Switch {
    let z = crate::ui::zoom::factor();
    let size = if z >= 1.5 {
        gpui_kit::component::Size::Large
    } else if z < 0.9 {
        gpui_kit::component::Size::Small
    } else {
        gpui_kit::component::Size::Medium
    };
    gpui_kit::component::switch::Switch::new(id)
        .checked(on)
        .with_size(size)
}

/// One option of a [`segmented`] control: its words, an optional tooltip, and whether it is the
/// one chosen.
pub struct Segment {
    pub label: SharedString,
    pub tip: Option<SharedString>,
    pub chosen: bool,
}

impl Segment {
    pub fn new(label: impl Into<SharedString>, chosen: bool) -> Self {
        Self {
            label: label.into(),
            tip: None,
            chosen,
        }
    }

    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }
}

type OnPick = std::rc::Rc<dyn Fn(usize, &mut gpui_kit::Window, &mut gpui_kit::App)>;

/// A group of exclusive options drawn as quiet ghost buttons in one bordered box, as
/// [`icon_segmented`] does: a switch must not compete with the panel's real action.
pub fn segmented(
    id: &'static str,
    options: Vec<Segment>,
    on_pick: impl Fn(usize, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    border: gpui_kit::Hsla,
) -> gpui_kit::Div {
    use crate::ui::size::Radius as _;
    use gpui_kit::ParentElement as _;
    use gpui_kit::component::Selectable as _;
    let on_pick: OnPick = std::rc::Rc::new(on_pick);
    gpui_kit::div()
        .flex()
        .flex_none()
        .items_center()
        .border_1()
        .border_color(border)
        .radius_box()
        .children(options.into_iter().enumerate().map(|(i, o)| {
            let f = on_pick.clone();
            let mut b = ghost((id, i), Size::Small)
                .px_2()
                .label(o.label)
                .selected(o.chosen)
                .on_click(move |_, w, cx| f(i, w, cx));
            if let Some(t) = o.tip {
                b = b.tooltip(t);
            }
            crate::ui::toolbar::pointer(b, !o.chosen)
        }))
}

/// A compact ghost button showing only `icon`, named by its tooltip `tip` (the diff header, a
/// hunk's actions). `chosen` marks a toggle that is on.
pub fn icon(
    id: impl Into<ElementId>,
    icon: gpui_kit::assets::IconName,
    tip: impl Into<SharedString>,
    chosen: bool,
) -> Button {
    use gpui_kit::component::Selectable as _;
    ghost(id, Size::Small)
        .icon(crate::ui::icons::row(icon))
        .tooltip(tip)
        .selected(chosen)
}

/// One option of an [`icon_segmented`] control: its picture, its name (the tooltip) and whether
/// it is the one chosen.
pub struct IconSegment {
    pub icon: gpui_kit::assets::IconName,
    pub tip: SharedString,
    pub chosen: bool,
}

/// A group of exclusive options drawn as [`icon`] buttons in one bordered box, the chosen one
/// shown selected (Unified / Split, Words / Letters / Lines in the diff header).
pub fn icon_segmented(
    id: &'static str,
    options: Vec<IconSegment>,
    on_pick: impl Fn(usize, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    border: gpui_kit::Hsla,
) -> gpui_kit::Div {
    use crate::ui::size::Radius as _;
    use gpui_kit::ParentElement as _;
    let on_pick: OnPick = std::rc::Rc::new(on_pick);
    gpui_kit::div()
        .flex()
        .flex_none()
        .items_center()
        .border_1()
        .border_color(border)
        .radius_box()
        .children(options.into_iter().enumerate().map(|(i, o)| {
            let f = on_pick.clone();
            crate::ui::toolbar::pointer(
                icon((id, i), o.icon, o.tip, o.chosen).on_click(move |_, w, cx| f(i, w, cx)),
                !o.chosen,
            )
        }))
}
