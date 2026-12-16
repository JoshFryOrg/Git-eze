//! The clone dialog (the simplicity plan's S4c, audit 16): the address, "Save in" with a Choose
//! button, and one quiet line saying where the copy will land, updated as you type (the
//! repository's name is added inside a folder that already holds files). The shared dialog
//! footer: Cancel, then Clone (primary, regular), which stays off until there is an address.
//! Enter in either field clones.

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};

use super::*;
use crate::git::branch_ops;
use crate::ui::button::{self, Size};
use crate::ui::zoom::px;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::checkbox::Checkbox;
use std::cell::Cell;
use std::rc::Rc;

/// The clone dialog's More options (N3c), closed by default.
#[derive(Clone, Default)]
struct Extra {
    open: Rc<Cell<bool>>,
    partial: Rc<Cell<bool>>,
    sparse: Rc<Cell<bool>>,
}

impl Extra {
    fn options(&self) -> crate::git::large::CloneOptions {
        crate::git::large::CloneOptions {
            partial: self.partial.get(),
            sparse: self.sparse.get(),
        }
    }
}

impl Workspace {
    pub(super) fn clone_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let home = directories::UserDirs::new()
            .map(|d| d.home_dir().display().to_string())
            .unwrap_or_default();
        let extra = Extra::default();
        let url = cx.new(|cx| InputState::new(window, cx).placeholder(s::CLONE_URL_HINT));
        let folder = cx.new(|cx| InputState::new(window, cx).default_value(home));
        for input in [&url, &folder] {
            let (u, f, x) = (url.clone(), folder.clone(), extra.clone());
            cx.subscribe_in(input, window, move |this, _, ev: &InputEvent, w, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.clone_go(&u, &f, x.options(), w, cx);
                }
            })
            .detach();
        }
        let weak = cx.entity().downgrade();
        let (u0, f0) = (url.clone(), folder.clone());
        window.open_dialog(cx, move |dialog, _, cx| {
            let (u, f) = (u0.clone(), f0.clone());
            let x = extra.clone();
            let address = u.read(cx).value().trim().to_string();
            let save_in = f.read(cx).value().trim().to_string();
            let target = branch_ops::clone_target(&address, std::path::Path::new(&save_in));
            let theme = cx.theme().clone();
            let label = |text: &'static str| div().text_sm().child(text);
            let (wc, wo, wb) = (weak.clone(), weak.clone(), weak.clone());
            let (uc, fc, fb) = (u.clone(), f.clone(), f.clone());
            let body = div()
                .flex()
                .flex_col()
                .gap(rems(0.75))
                .w_full()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(rems(0.25))
                        .child(label(s::CLONE_URL))
                        .child(crate::ui::size::field(Input::new(&u))),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(rems(0.25))
                        .child(label(s::CLONE_SAVE_IN))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(rems(0.5))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(crate::ui::size::field(Input::new(&f))),
                                )
                                .child(
                                    button::secondary("clone-choose", Size::Regular)
                                        .label(s::CLONE_CHOOSE)
                                        .on_click(move |_, w, cx| {
                                            let fb = fb.clone();
                                            let _ = wb.update(cx, |this, cx| {
                                                this.clone_choose(fb, w, cx)
                                            });
                                        }),
                                ),
                        ),
                )
                .child({
                    let o = x.open.clone();
                    button::secondary("clone-more", Size::Small)
                        .label(if x.open.get() {
                            format!("▾ {}", s::SET_MORE)
                        } else {
                            format!("▸ {}", s::SET_MORE)
                        })
                        .on_click(move |_, w, _| {
                            o.set(!o.get());
                            w.refresh();
                        })
                })
                .when(x.open.get(), |d| {
                    let (p, sp) = (x.partial.clone(), x.sparse.clone());
                    d.child(
                        Checkbox::new("clone-partial")
                            .label(s::CLONE_PARTIAL)
                            .checked(x.partial.get())
                            .on_click(move |c: &bool, w, _| {
                                p.set(*c);
                                w.refresh();
                            }),
                    )
                    .child(
                        Checkbox::new("clone-sparse")
                            .label(s::CLONE_SPARSE)
                            .checked(x.sparse.get())
                            .on_click(move |c: &bool, w, _| {
                                sp.set(*c);
                                w.refresh();
                            }),
                    )
                })
                .when(!address.is_empty() && !save_in.is_empty(), |d| {
                    d.child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(format!("{} {}", s::CLONE_INTO, target.display())),
                    )
                });
            let footer = crate::ui::pattern::dialog_footer()
                .child(
                    button::secondary("clone-cancel", Size::Regular)
                        .label(s::CANCEL)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = wo.update(cx, |_, cx| cx.notify());
                        }),
                )
                .child(
                    button::primary("clone-go", Size::Regular)
                        .label(s::CLONE)
                        .disabled(address.is_empty())
                        .on_click(move |_, w, cx| {
                            let o = x.options();
                            let _ = wc.update(cx, |this, cx| this.clone_go(&uc, &fc, o, w, cx));
                        }),
                );
            dialog
                .title(s::CLONE_TITLE)
                .w(px(520.))
                .child(body)
                .footer(footer)
        });
        url.update(cx, |i, cx| i.focus(window, cx));
    }

    /// Choose: a folder picker that fills "Save in".
    fn clone_choose(
        &mut self,
        folder: Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(s::CLONE_SAVE_IN.into()),
        });
        cx.spawn_in(window, async move |_, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = folder.update_in(cx, |i, w, cx| {
                    i.set_value(path.display().to_string(), w, cx)
                });
            }
        })
        .detach();
    }

    /// Clone (or Enter): closes the dialog and starts the clone, when there is an address.
    fn clone_go(
        &mut self,
        url: &Entity<InputState>,
        folder: &Entity<InputState>,
        opts: crate::git::large::CloneOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let address = url.read(cx).value().trim().to_string();
        if address.is_empty() {
            return;
        }
        let save_in = folder.read(cx).value().trim().to_string();
        let dest = branch_ops::clone_target(&address, std::path::Path::new(&save_in));
        window.close_dialog(cx);
        self.start_clone(address, dest, opts, window, cx);
    }
}
