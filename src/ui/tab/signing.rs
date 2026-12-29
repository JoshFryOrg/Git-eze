//! Commit signing (N3d): set up SSH or GPG signing (the keys found here, the `git config`
//! commands under Details, run after a confirmation), and the verified marks on graph rows and
//! in the commit panel (`git::signing`, git's `%G?`).

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::checkbox::Checkbox;

use super::branches::error_text;
use super::*;
use crate::git::signing::{self, Scope, Sig, SigningKey};
use crate::ui::button::{self, Size};
use crate::ui::zoom::px;

/// How many of the newest commits get their signatures read for the graph.
const SIG_ROWS: usize = 300;

fn sig_words(sig: Sig) -> &'static str {
    match sig {
        Sig::Verified => s::SIG_VERIFIED.get(),
        Sig::Unverified => s::SIG_UNVERIFIED.get(),
        Sig::Bad => s::SIG_BAD.get(),
        Sig::None => "",
    }
}

impl Tab {
    /// Reads the signatures of the newest commits not read yet, in the background.
    pub(super) fn read_signatures(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let ids: Vec<String> = state
            .commits
            .iter()
            .take(SIG_ROWS)
            .filter(|c| !state.sigs.contains_key(&c.id))
            .map(|c| c.id.clone())
            .collect();
        if ids.is_empty() {
            return;
        }
        let repo = state.repo.clone();
        let root = repo.root.clone();
        cx.spawn(async move |this, cx| {
            let found = async move { repo.signatures(&ids).await.unwrap_or_default() }.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(st) = this.repo.as_mut().filter(|s| s.repo.root == root) {
                    st.sigs.extend(found);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn sig_of(&self, id: &str) -> Option<(Sig, String)> {
        self.repo
            .as_ref()?
            .sigs
            .get(id)
            .filter(|(s, _)| *s != Sig::None)
            .cloned()
    }

    /// A signed commit's lock on its graph row: green when verified, red when bad, grey when
    /// git cannot vouch for it.
    pub(super) fn sig_mark(
        &self,
        ix: usize,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (sig, signer) = self.sig_of(id)?;
        let theme = cx.theme();
        let colour = match sig {
            Sig::Verified => theme.success,
            Sig::Bad => theme.danger,
            _ => theme.muted_foreground,
        };
        let tip = if signer.is_empty() {
            sig_words(sig).to_string()
        } else {
            format!("{}: {signer}", sig_words(sig))
        };
        Some(
            div()
                .id(("row-sig", ix))
                .flex_none()
                .pr_1()
                .text_color(colour)
                .child(crate::ui::icons::inline(crate::ui::icons::LOCKED))
                .tooltip(crate::ui::menus::tip(tip))
                .into_any_element(),
        )
    }

    /// The commit panel's signature line.
    pub(super) fn render_signature(&self, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (sig, signer) = self.sig_of(id)?;
        let theme = cx.theme();
        let colour = match sig {
            Sig::Verified => theme.success,
            Sig::Bad => theme.danger,
            _ => theme.muted_foreground,
        };
        let text = if signer.is_empty() {
            sig_words(sig).to_string()
        } else {
            crate::msg!("sig-by-sig-signer", sig = sig_words(sig), signer)
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap_1()
                .text_xs()
                .text_color(colour)
                .child(crate::ui::icons::inline(crate::ui::icons::LOCKED))
                .child(clip("detail-sig", text))
                .into_any_element(),
        )
    }

    /// "Set up commit signing": finds the keys here, then offers them.
    pub(super) fn open_signing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        let log = self.log.clone();
        cx.spawn_in(window, async move |this, cx| {
            // The .ssh folder is read on the background pool (disk only); gpg and git are awaited.
            let mut keys = cx
                .background_spawn(async move {
                    directories::UserDirs::new()
                        .map(|d| signing::ssh_keys(&d.home_dir().join(".ssh")))
                        .unwrap_or_default()
                })
                .await;
            keys.extend(signing::gpg_keys(std::path::Path::new("gpg"), &repo.root, &log).await);
            let config = repo.signing_config().await;
            let _ = this.update_in(cx, |this, w, cx| this.signing_dialog(keys, config, w, cx));
        })
        .detach();
    }

    fn signing_dialog(
        &mut self,
        keys: Vec<SigningKey>,
        config: signing::SigningConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pick = Rc::new(Cell::new(0usize));
        let everywhere = Rc::new(Cell::new(false));
        let details = Rc::new(Cell::new(false));
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let mut body = div().flex().flex_col().gap_2().text_sm();
            body = body.child(if config.sign_commits {
                s::SIGNING_ON
            } else {
                s::SIGNING_OFF
            });
            if keys.is_empty() {
                body = body.child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child(s::SIGNING_NO_KEYS),
                );
            }
            for (i, k) in keys.iter().enumerate() {
                let p = pick.clone();
                body = body.child(
                    div()
                        .id(("sign-key", i))
                        .flex()
                        .gap_2()
                        .px_1()
                        .radius_row()
                        .cursor_pointer()
                        .when(pick.get() == i, |d| d.bg(theme.list_active))
                        .hover(|d| d.bg(theme.list_hover))
                        .child(clip(("sign-key-label", i), k.label()).flex_1())
                        .on_click(move |_, w, _| {
                            p.set(i);
                            w.refresh();
                        }),
                );
            }
            let scope = if everywhere.get() {
                Scope::User
            } else {
                Scope::Repo
            };
            if !keys.is_empty() {
                let e = everywhere.clone();
                body = body.child(
                    Checkbox::new("sign-everywhere")
                        .label(s::SIGNING_EVERYWHERE)
                        .checked(everywhere.get())
                        .on_click(move |c: &bool, w, _| {
                            e.set(*c);
                            w.refresh();
                        }),
                );
                let d = details.clone();
                body = body.child(
                    button::secondary("sign-details", Size::Small)
                        .label(if details.get() {
                            format!("▾ {}", s::SET_DETAILS)
                        } else {
                            format!("▸ {}", s::SET_DETAILS)
                        })
                        .on_click(move |_, w, _| {
                            d.set(!d.get());
                            w.refresh();
                        }),
                );
                if details.get()
                    && let Some(k) = keys.get(pick.get())
                {
                    for (i, c) in signing::setup_commands(k, scope).iter().enumerate() {
                        body = body.child(
                            clip(("sign-cmd", i), format!("git {}", c.join(" ")))
                                .text_xs()
                                .font_family(theme.mono_font_family.clone())
                                .text_color(theme.muted_foreground),
                        );
                    }
                }
            }
            let chosen = keys.get(pick.get()).cloned();
            let weak = weak.clone();
            dialog
                .title(s::SIGNING_TITLE)
                .w(px(560.))
                .child(body)
                .footer(
                    crate::ui::pattern::dialog_footer()
                        .child(
                            button::secondary("sign-cancel", Size::Regular)
                                .label(s::CANCEL)
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        )
                        .when_some(chosen, |f, key| {
                            f.child(
                                button::primary("sign-go", Size::Regular)
                                    .label(s::SIGNING_GO)
                                    .on_click(move |_, w, cx| {
                                        w.close_dialog(cx);
                                        let key = key.clone();
                                        let _ = weak
                                            .update(cx, |t, cx| t.apply_signing(key, scope, w, cx));
                                    }),
                            )
                        }),
                )
        });
    }

    fn apply_signing(
        &mut self,
        key: SigningKey,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let where_ = match scope {
            Scope::Repo => s::SIGNING_HERE,
            Scope::User => s::SIGNING_ALL,
        };
        let cmds = signing::setup_commands(&key, scope)
            .iter()
            .map(|c| format!("git {}", c.join(" ")))
            .collect::<Vec<_>>()
            .join("\n");
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::SIGNING_TITLE.get(), s::SIGNING_GO.get()),
            format!("{} {}\n{where_}\n\n{cmds}", s::SIGNING_CONFIRM, key.label()),
            move |this, w, cx| {
                let key = key.clone();
                this.doing(s::SAVING_SETTING, "");
                this.run_write(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.set_up_signing(&key, scope)
                            .await
                            .map_err(|e| error_text(&e))
                    },
                    |this, _, cx| {
                        this.op_notice = Some(s::SIGNING_DONE.into());
                        cx.notify();
                    },
                );
            },
        );
    }
}
