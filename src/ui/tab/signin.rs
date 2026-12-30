//! The ACCOUNTS section at the top of the Settings page (phase 18b): a short list of the GitHub
//! accounts, each with its picture, @login, the repositories that use it, Sign out and Use here,
//! and an Add account button that opens the sign-in dialog (`signin_dialog`). Pure parts in
//! `github::signin`.

use super::*;
use crate::forge::github::accounts::Account;
use crate::forge::github::signin::{self, AccountStatus, GitWay, SigninState};
use crate::ui::icons;
use crate::ui::zoom::px;

/// What the Accounts section shows, read when the Settings page opens.
#[derive(Clone, Default)]
pub(super) struct AccountsInfo {
    pub accounts: Option<Vec<AccountStatus>>,
    /// How git signs in on this computer.
    pub git: Option<GitWay>,
    /// The last action's result: a notice or gh's error.
    pub note: Option<Result<String, String>>,
}

impl Tab {
    /// Reads gh's accounts off the UI thread, and starts fetching their pictures.
    pub(super) fn read_accounts_info(&mut self, cx: &mut Context<Self>) {
        let (gh, log) = (self.settings.gh(), self.log.clone());
        let git = self.settings.git();
        cx.spawn(async move |this, cx| {
            let (list, way) = async move {
                let data = crate::app::settings::data_dir();
                smol::future::zip(
                    signin::statuses(&gh, &log, data.as_deref()),
                    signin::read_git_signin(&git, &log),
                )
                .await
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                for a in &list {
                    this.request_owner_picture(a.login.clone(), cx);
                }
                this.accounts_info.accounts = Some(list);
                this.accounts_info.git = Some(way);
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs one step off the UI thread, then reads the accounts again.
    fn accounts_step<F>(
        &mut self,
        f: impl FnOnce(std::path::PathBuf, CommandLog) -> F + 'static,
        done: &'static str,
        cx: &mut Context<Self>,
    ) where
        F: std::future::Future<Output = Result<(), GitError>> + 'static,
    {
        let (gh, log) = (self.settings.gh(), self.log.clone());
        cx.spawn(async move |this, cx| {
            let r = f(gh, log).await;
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
            s::ACCTS_SIGN_OUT_TITLE.get(),
            crate::msg!("accts-sign-out-body-login", login),
            s::ACCTS_SIGN_OUT.get(),
            move |this, _, cx| {
                let (login, dir) = (a.login.clone(), a.config_dir.clone());
                this.accounts_step(
                    move |gh, log| async move {
                        signin::sign_out(&gh, &log, &login, dir.as_deref()).await
                    },
                    s::ACCTS_SIGNED_OUT.get(),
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
            .map(|(path, _)| self.settings.repo_name(std::path::Path::new(path)))
            .collect()
    }

    /// The Accounts section of the Settings page.
    pub(super) fn render_accounts_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let info = self.accounts_info.clone();
        let list = info.accounts.clone().unwrap_or_default();
        let here = self.shown_gh_account(cx).map(|a| a.login);
        let mut col = div().id("accounts-settings").flex().flex_col().gap_2();
        if info.accounts.is_none() {
            col = col.child(crate::ui::pattern::loading(s::LOADING, cx));
        } else if list.is_empty() {
            col = col.child(div().child(s::ACCTS_NONE));
        }
        let default = signin::default_account(&list).cloned();
        for (i, a) in list.into_iter().enumerate() {
            let face = super::avatar_face(
                self.avatars.get(&avatar::owner_key(&a.login)),
                &a.login,
                px(28.),
                &theme,
            );
            let repos = self.repos_using(&a.login);
            let list = repos.join(", ");
            let used = match (default.as_ref() == Some(&a), repos.is_empty()) {
                (true, true) => s::ACCTS_DEFAULT.to_string(),
                (true, false) => crate::msg!("accts-default-and-list", list),
                (false, true) => s::ACCTS_UNUSED.to_string(),
                (false, false) => crate::msg!("accts-used-by-list", list),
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
                            crate::ui::button::secondary(
                                ("acct-use", i),
                                crate::ui::button::Size::Small,
                            )
                            .label(s::ACCTS_USE_HERE)
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.switch_account(
                                        Account {
                                            kind: crate::forge::ForgeKind::GitHub,
                                            login: pick.login.clone(),
                                            host: None,
                                            config_dir: pick.config_dir.clone(),
                                        },
                                        cx,
                                    )
                                },
                            )),
                        )
                    })
                    .child(
                        crate::ui::button::ghost(("acct-out", i), crate::ui::button::Size::Small)
                            .label(s::ACCTS_SIGN_OUT)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.sign_out_github(out.clone(), w, cx)
                            })),
                    ),
            );
        }
        col = col.child(
            div().flex().child(
                crate::ui::button::primary("acct-add", crate::ui::button::Size::Regular)
                    .icon(icons::ADD_ACCOUNT)
                    .label(s::ACCTS_ADD_ACCOUNT)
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
        if let Some(way) = info.git {
            col = col.child(how_signed_in(way, default.as_ref(), &theme));
        }
        col.into_any_element()
    }
}

/// What signs in for git and what for GitHub's pages, side by side: they are two sign-ins, and an
/// account picked for a repository changes only the second (maintainer, 2026-12-30: "make it clear
/// within accounts how things are authenticated on the machine").
fn how_signed_in(
    way: GitWay,
    default: Option<&AccountStatus>,
    theme: &gpui_kit::component::Theme,
) -> Div {
    let gh = |none: String| {
        default.map_or(none, |a| {
            crate::msg!("accts-through-gh", login = a.login.clone())
        })
    };
    let git = match way {
        GitWay::CredentialManager => s::ACCTS_GIT_MANAGER.to_string(),
        GitWay::Gh => gh(s::ACCTS_GIT_NONE.to_string()),
        GitWay::Keychain => s::ACCTS_GIT_KEYCHAIN.to_string(),
        GitWay::Other => s::ACCTS_GIT_OTHER.to_string(),
        GitWay::Nothing => s::ACCTS_GIT_NONE.to_string(),
    };
    let row = |id: &'static str, what: &'static str, who: String| {
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(clip(id, what))
            .child(
                clip(SharedString::from(format!("{id}-by")), who)
                    .text_xs()
                    .text_color(theme.muted_foreground),
            )
    };
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(crate::ui::pattern::heading(s::ACCTS_HOW))
        .child(row("acct-how-git", s::ACCTS_HOW_GIT.get(), git))
        .child(row(
            "acct-how-forge",
            s::ACCTS_HOW_FORGE.get(),
            gh(s::ACCTS_FORGE_NONE.to_string()),
        ))
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(s::ACCTS_HOW_KEPT),
        )
}
