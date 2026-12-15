//! The ACCOUNTS section at the top of the Settings page (phase 18b): a short list of the GitHub
//! accounts, each with its picture, @login, the repositories that use it, Sign out and Use here,
//! and an Add account button that opens the sign-in dialog (`signin_dialog`). Pure parts in
//! `github::signin`.

use gpui_kit::component::Sizable as _;

use super::*;
use crate::github::accounts::Account;
use crate::github::signin::{self, AccountStatus, SigninState};
use crate::ui::icons;
use crate::ui::zoom::px;

/// What the Accounts section shows, read when the Settings page opens.
#[derive(Clone, Default)]
pub(super) struct AccountsInfo {
    pub accounts: Option<Vec<AccountStatus>>,
    /// The last action's result: a notice or gh's error.
    pub note: Option<Result<String, String>>,
}

impl Workspace {
    /// Reads gh's accounts off the UI thread, and starts fetching their pictures.
    pub(super) fn read_accounts_info(&mut self, cx: &mut Context<Self>) {
        let (gh, log) = (self.settings.gh(), self.log.clone());
        cx.spawn(async move |this, cx| {
            let list = cx
                .background_spawn(async move {
                    let data = crate::app::settings::data_dir();
                    signin::statuses(&gh, &log, data.as_deref())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                for a in &list {
                    this.request_owner_picture(a.login.clone(), cx);
                }
                this.accounts_info.accounts = Some(list);
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs one step off the UI thread, then reads the accounts again.
    fn accounts_step(
        &mut self,
        f: impl FnOnce(&std::path::Path, &CommandLog) -> Result<(), GitError> + Send + 'static,
        done: &'static str,
        cx: &mut Context<Self>,
    ) {
        let (gh, log) = (self.settings.gh(), self.log.clone());
        cx.spawn(async move |this, cx| {
            let r = cx.background_spawn(async move { f(&gh, &log) }).await;
            let _ = this.update(cx, |this, cx| {
                this.accounts_info.note = Some(match r {
                    Ok(()) => Ok(done.to_string()),
                    Err(e) => Err(e.to_string()),
                });
                this.read_accounts_info(cx);
                crate::ui::app_state::read_gh_accounts(cx);
            });
        })
        .detach();
    }

    fn sign_out_github(&mut self, a: AccountStatus, w: &mut Window, cx: &mut Context<Self>) {
        let login = a.login.clone();
        self.confirm(
            w,
            cx,
            s::ACCTS_SIGN_OUT_TITLE,
            format!("{} {login}?", s::ACCTS_SIGN_OUT_BODY),
            s::ACCTS_SIGN_OUT,
            move |this, _, cx| {
                let (login, dir) = (a.login.clone(), a.config_dir.clone());
                this.accounts_step(
                    move |gh, log| signin::sign_out(gh, log, &login, dir.as_deref()),
                    s::ACCTS_SIGNED_OUT,
                    cx,
                );
            },
        );
    }

    /// The names of the repositories whose saved account is `login`.
    fn repos_using(&self, login: &str) -> Vec<String> {
        self.settings
            .repos
            .iter()
            .filter(|(_, p)| {
                p.gh_account
                    .as_ref()
                    .is_some_and(|a| a.login.eq_ignore_ascii_case(login))
            })
            .map(|(path, _)| {
                std::path::Path::new(path)
                    .file_name()
                    .map_or(path.clone(), |n| n.to_string_lossy().into_owned())
            })
            .collect()
    }

    /// The Accounts section of the Settings page.
    pub(super) fn render_accounts_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let info = self.accounts_info.clone();
        let list = info.accounts.clone().unwrap_or_default();
        let here = self.shown_gh_account(cx).map(|a| a.login);
        let mut col = div()
            .id("accounts-settings")
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.muted)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(Icon::new(IconName::Users).small())
                    .child(s::ACCTS_HEADING),
            );
        if info.accounts.is_none() {
            col = col.child(div().text_color(theme.muted_foreground).child(s::LOADING));
        } else if list.is_empty() {
            col = col.child(div().child(s::ACCTS_NONE));
        }
        for (i, a) in list.into_iter().enumerate() {
            let face = super::avatar_face(
                self.avatars.get(&avatar::owner_key(&a.login)),
                &a.login,
                px(28.),
                &theme,
            );
            let repos = self.repos_using(&a.login);
            let used = if repos.is_empty() {
                s::ACCTS_UNUSED.to_string()
            } else {
                format!("{}: {}", s::ACCTS_USED_BY, repos.join(", "))
            };
            let is_here = here
                .as_deref()
                .is_some_and(|h| h.eq_ignore_ascii_case(&a.login));
            let (out, pick) = (a.clone(), a.clone());
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(face)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(clip(("acct-login", i), format!("@{}", a.login)))
                            .child(
                                clip(("acct-used", i), used)
                                    .text_xs()
                                    .text_color(theme.muted_foreground),
                            ),
                    )
                    .when(a.state == SigninState::Expired, |d| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(theme.red)
                                .child(s::ACCTS_EXPIRED),
                        )
                    })
                    .when(self.repo.is_some() && !is_here, |d| {
                        d.child(
                            Button::new(("acct-use", i))
                                .label(s::ACCTS_USE_HERE)
                                .map(crate::ui::size::small)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.switch_account(
                                        Account {
                                            login: pick.login.clone(),
                                            config_dir: pick.config_dir.clone(),
                                        },
                                        cx,
                                    )
                                })),
                        )
                    })
                    .child(
                        Button::new(("acct-out", i))
                            .ghost()
                            .label(s::ACCTS_SIGN_OUT)
                            .map(crate::ui::size::small)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.sign_out_github(out.clone(), w, cx)
                            })),
                    ),
            );
        }
        col = col.child(
            div().flex().child(
                Button::new("acct-add")
                    .primary()
                    .icon(icons::ADD_ACCOUNT)
                    .label(s::ACCTS_ADD_ACCOUNT)
                    .map(crate::ui::size::regular)
                    .on_click(cx.listener(|this, _, w, cx| this.open_sign_in(None, w, cx))),
            ),
        );
        match &info.note {
            Some(Ok(t)) => {
                col = col.child(div().text_sm().text_color(theme.green).child(t.clone()))
            }
            Some(Err(e)) => {
                col = col.child(div().text_sm().text_color(theme.danger).child(e.clone()))
            }
            None => {}
        }
        col.into_any_element()
    }
}
