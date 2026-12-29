//! "Publish this repository" (the simplicity plan's S4b, audit fix 2): Push in a repository with
//! no remote opens this two-screen dialog instead of git's error. Screen one picks the way
//! (create it on GitHub, the default, or an existing remote address); screen two asks the one
//! thing that way needs (a name, taken from the folder, with Private on; or the address). Then
//! the repository is created through gh, added as `origin` by the user's git, and pushed with
//! its upstream set. With no gh account, "Create it on GitHub" goes through the sign-in dialog
//! first and comes back here. Pure parts in `github::publish`.

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::Dialog;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::radio::{Radio, RadioGroup};

use super::*;
use crate::forge::github::publish;
use crate::ui::button::{self, Size};
use crate::ui::zoom::px;

/// Which screen of the dialog is showing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PubScreen {
    /// GitHub or an address.
    #[default]
    Choose,
    /// The name (GitHub) or the address.
    Details,
}

/// The dialog's state, on the workspace while it is open.
#[derive(Clone)]
pub(super) struct PublishFlow {
    pub screen: PubScreen,
    /// Create on GitHub (the default) rather than use an address.
    pub github: bool,
    pub private: bool,
    pub name: Entity<InputState>,
    pub url: Entity<InputState>,
    pub error: Option<String>,
}

impl Tab {
    /// Opens the dialog; `at_details` starts on the name screen (back from signing in).
    pub(super) fn open_publish(
        &mut self,
        at_details: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.repo.as_ref().map(|s| s.repo.root.clone()) else {
            return;
        };
        let suggested = publish::suggested_name(&root);
        let name = cx.new(|cx| InputState::new(window, cx).default_value(suggested));
        let url = cx.new(|cx| InputState::new(window, cx).placeholder(s::PUB_URL_HINT));
        for input in [&name, &url] {
            cx.subscribe_in(input, window, |this, _, ev: &InputEvent, w, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.publish_next(w, cx);
                }
            })
            .detach();
        }
        self.publish_flow = Some(PublishFlow {
            screen: if at_details {
                PubScreen::Details
            } else {
                PubScreen::Choose
            },
            github: true,
            private: true,
            name: name.clone(),
            url,
            error: None,
        });
        if at_details {
            name.update(cx, |i, cx| i.focus(window, cx));
        }
        let weak = cx.entity().downgrade();
        let (ok, cancel) = (weak.clone(), weak.clone());
        window.open_dialog(cx, move |dialog, window, cx| {
            let (ok, cancel) = (ok.clone(), cancel.clone());
            let dialog = dialog
                .title(s::PUB_TITLE)
                .w(px(460.))
                .on_ok(move |_, w, cx| {
                    let _ = ok.update(cx, |this, cx| this.publish_next(w, cx));
                    false
                })
                .on_cancel(move |_, _, cx| {
                    let _ = cancel.update(cx, |this, cx| {
                        this.publish_flow = None;
                        cx.notify();
                    });
                    true
                });
            match weak.upgrade() {
                Some(ws) => ws.update(cx, |this, cx| this.render_publish(dialog, window, cx)),
                None => dialog,
            }
        });
    }

    /// Whether gh is known to have no account at all (still reading counts as unknown).
    fn publish_needs_sign_in(&self, cx: &App) -> bool {
        self.gh_config_dir(cx).is_none()
            && cx
                .global::<app_state::AppState>()
                .gh_accounts
                .as_ref()
                .is_some_and(|l| l.is_empty())
    }

    /// Next (Enter): the second screen, or Publish on it.
    fn publish_next(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.publish_flow.clone() else {
            return;
        };
        match f.screen {
            PubScreen::Choose => {
                if f.github && self.publish_needs_sign_in(cx) {
                    // Sign in first; the sign-in dialog brings us back to the name screen.
                    w.close_dialog(cx);
                    self.publish_flow = None;
                    self.open_sign_in(Some(super::signin_dialog::After::Publish), w, cx);
                    return;
                }
                if let Some(g) = self.publish_flow.as_mut() {
                    g.screen = PubScreen::Details;
                    g.error = None;
                }
                let input = if f.github { f.name } else { f.url };
                input.update(cx, |i, cx| i.focus(w, cx));
                cx.notify();
            }
            PubScreen::Details => self.publish_go(w, cx),
        }
    }

    fn publish_back(&mut self, cx: &mut Context<Self>) {
        if let Some(g) = self.publish_flow.as_mut() {
            g.screen = PubScreen::Choose;
            g.error = None;
        }
        cx.notify();
    }

    /// Publish: create on GitHub (or take the address), add it as `origin`, push with the
    /// upstream set. Runs as a long command with its progress banner.
    fn publish_go(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.publish_flow.clone() else {
            return;
        };
        let (name, url) = (
            publish::clean_name(&f.name.read(cx).value()),
            f.url.read(cx).value().trim().to_string(),
        );
        let problem = if f.github && name.is_empty() {
            Some(s::PUB_NEED_NAME)
        } else if !f.github && url.is_empty() {
            Some(s::PUB_NEED_URL)
        } else {
            None
        };
        if let Some(p) = problem {
            if let Some(g) = self.publish_flow.as_mut() {
                g.error = Some(p.into());
            }
            cx.notify();
            return;
        }
        w.close_dialog(cx);
        self.publish_flow = None;
        let (gh, log, config_dir) = (self.settings.gh(), self.log.clone(), self.gh_config_dir(cx));
        let (github, private) = (f.github, f.private);
        let done = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let shown = done.clone();
        self.run_long_full(
            s::PUB_WORKING,
            w,
            cx,
            move |r, p| async move {
                let (r, p) = (&r, &p);
                {
                    let url = if github {
                        publish::create(&gh, &r.root, log, config_dir.as_deref(), &name, private)
                            .await
                            .map_err(|e| publish_error_text(&e))?
                    } else {
                        url
                    };
                    r.add_remote("origin", &url)
                        .await
                        .map_err(|e| branches::error_text(&e))?;
                    if let Ok(mut d) = done.lock() {
                        d.clone_from(&url);
                    }
                    r.push_branch_with(false, false, false, p)
                        .await
                        .map_err(|e| branches::error_text(&e))
                }
            },
            move |this, _, cx| {
                let url = shown.lock().map(|u| u.clone()).unwrap_or_default();
                this.op_notice = Some(crate::msg!("pub-done-url", url));
                cx.notify();
            },
            |this, e, _, cx| {
                this.op_error = Some(e);
                cx.notify();
            },
        );
    }

    fn render_publish(
        &mut self,
        dialog: Dialog,
        _w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Dialog {
        let Some(f) = self.publish_flow.clone() else {
            return dialog;
        };
        let theme = cx.theme().clone();
        let mut body = div().flex().flex_col().gap(rems(0.75)).w_full();
        let cancel = button::secondary("pub-cancel", Size::Regular)
            .label(s::CANCEL)
            .on_click(cx.listener(|this, _, w, cx| {
                w.close_dialog(cx);
                this.publish_flow = None;
                cx.notify();
            }));
        let next = |label: &'static str, cx: &mut Context<Self>| {
            button::primary("pub-next", Size::Regular)
                .label(label)
                .on_click(cx.listener(|this, _, w, cx| this.publish_next(w, cx)))
        };
        let mut footer = crate::ui::pattern::dialog_footer();
        match f.screen {
            PubScreen::Choose => {
                body = body.child(div().child(s::PUB_LINE)).child(
                    RadioGroup::vertical("pub-way")
                        .child(Radio::new("pub-way-github").label(s::PUB_WAY_GITHUB))
                        .child(Radio::new("pub-way-url").label(s::PUB_WAY_URL))
                        .selected_index(Some(if f.github { 0 } else { 1 }))
                        .on_click(cx.listener(|this, ix: &usize, _, cx| {
                            if let Some(g) = this.publish_flow.as_mut() {
                                g.github = *ix == 0;
                            }
                            cx.notify();
                        })),
                );
                footer = footer.child(cancel).child(next(s::SI_NEXT.get(), cx));
            }
            PubScreen::Details => {
                let field = |label: &'static str, input: &Entity<InputState>| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(rems(0.25))
                        .child(div().text_sm().child(label))
                        .child(Input::new(input).cleanable(true))
                };
                body = if f.github {
                    body.child(field(s::PUB_NAME.get(), &f.name)).child(
                        Checkbox::new("pub-private")
                            .label(s::PUB_PRIVATE)
                            .checked(f.private)
                            .on_click(cx.listener(|this, c: &bool, _, cx| {
                                if let Some(g) = this.publish_flow.as_mut() {
                                    g.private = *c;
                                }
                                cx.notify();
                            })),
                    )
                } else {
                    body.child(field(s::PUB_URL.get(), &f.url))
                };
                let back = button::secondary("pub-back", Size::Regular)
                    .label(s::SI_BACK)
                    .on_click(cx.listener(|this, _, _, cx| this.publish_back(cx)));
                footer = footer.child(back).child(next(s::PUB_PUBLISH.get(), cx));
            }
        }
        if let Some(e) = &f.error {
            body = body.child(div().text_sm().text_color(theme.danger).child(e.clone()));
        }
        dialog.child(body).footer(footer)
    }
}

/// gh's refusal to create the repository in one plain sentence where it is recognised.
fn publish_error_text(e: &crate::git::GitError) -> String {
    let text = branches::error_text(e);
    if text.contains("Name already exists") {
        s::PUB_NAME_TAKEN.to_string()
    } else {
        text
    }
}
