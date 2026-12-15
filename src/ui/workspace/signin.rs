//! The ACCOUNTS section at the top of the Settings page: every GitHub (gh) account with its state
//! and a Sign out button, how git signs in, and one button per sign-in action, each with a "Do it
//! yourself" panel showing the exact commands for this OS. Pure parts in `github::signin`.

use gpui_kit::component::Sizable as _;

use super::*;
use crate::github::accounts;
use crate::github::signin::{self, AccountStatus, Action, GitSignin, SigninState};

/// What the Accounts section shows, read when the Settings page opens.
#[derive(Clone, Default)]
pub(super) struct AccountsInfo {
    pub accounts: Option<Vec<AccountStatus>>,
    pub git: Option<GitSignin>,
    /// The "Do it yourself" panel open, if any.
    pub diy: Option<Action>,
    /// The last action's result: a notice or git's/gh's error.
    pub note: Option<Result<String, String>>,
    /// The "Sign in with a token" guide.
    pub token: super::token_login::TokenGuide,
}

impl Workspace {
    /// Reads gh's accounts and git's sign-in settings off the UI thread.
    pub(super) fn read_accounts_info(&mut self, cx: &mut Context<Self>) {
        let (gh, git, log) = (self.settings.gh(), self.settings.git(), self.log.clone());
        cx.spawn(async move |this, cx| {
            let (list, signin) = cx
                .background_spawn(async move {
                    let data = crate::app::settings::data_dir();
                    (
                        signin::statuses(&gh, &log, data.as_deref()),
                        signin::read_git_signin(&git, &log),
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.accounts_info.accounts = Some(list);
                this.accounts_info.git = Some(signin);
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs one sign-in step off the UI thread, then reads the accounts again.
    fn accounts_step(
        &mut self,
        f: impl FnOnce(&std::path::Path, &std::path::Path, &CommandLog) -> Result<(), GitError>
        + Send
        + 'static,
        done: &'static str,
        cx: &mut Context<Self>,
    ) {
        let (gh, git, log) = (self.settings.gh(), self.settings.git(), self.log.clone());
        cx.spawn(async move |this, cx| {
            let r = cx.background_spawn(async move { f(&gh, &git, &log) }).await;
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

    fn sign_in_github(&mut self, extra: bool, w: &mut Window, cx: &mut Context<Self>) {
        if extra {
            self.add_account(w, cx);
            return;
        }
        self.accounts_step(
            |gh, _, log| {
                let mut argv = vec![gh.display().to_string()];
                argv.extend(accounts::login_args());
                accounts::start_in_terminal(&argv, None, log)
            },
            s::ACCTS_TERMINAL_OPENED,
            cx,
        );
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
                    move |gh, _, log| signin::sign_out(gh, log, &login, dir.as_deref()),
                    s::ACCTS_SIGNED_OUT,
                    cx,
                );
            },
        );
    }

    fn use_gh_for_git(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let changes = signin::setup_git_changes(&self.settings.gh()).join("\n");
        self.confirm_as(
            w,
            cx,
            gpui_kit::component::button::ButtonVariant::Primary,
            (s::ACCTS_GIT_GH_TITLE, s::ACCTS_GIT_GH_OK),
            format!("{}\n\n{changes}", s::ACCTS_GIT_GH_BODY),
            |this, _, cx| {
                this.accounts_step(
                    |gh, _, log| signin::use_gh_for_git(gh, log),
                    s::ACCTS_GIT_GH_DONE,
                    cx,
                )
            },
        );
    }

    fn sign_in_other_host(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.prompt(
            w,
            cx,
            s::ACCTS_OTHER_TITLE,
            vec![(s::ACCTS_OTHER_URL, String::from("https://"))],
            s::ACCTS_OTHER_OK,
            |this, values, _, cx| {
                let url = values.into_iter().next().unwrap_or_default();
                let url = url.trim().to_string();
                this.accounts_step(
                    move |_, git, log| signin::start_gcm_login(git, &url, log),
                    s::ACCTS_TERMINAL_OPENED,
                    cx,
                );
            },
        );
    }

    /// The Accounts section of the Settings page.
    pub(super) fn render_accounts_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let info = self.accounts_info.clone();
        let gh = self.settings.gh();
        let extra_dir = crate::app::settings::data_dir()
            .map(|d| accounts::next_dir(&d))
            .unwrap_or_default();
        let os = std::env::consts::OS;
        let list = info.accounts.clone().unwrap_or_default();
        let any_signed_in = list.iter().any(|a| a.state == SigninState::SignedIn);
        let git = info.git.clone().unwrap_or_default();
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
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(s::ACCTS_INTRO),
            );
        // GitHub accounts.
        col = col.child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(s::ACCTS_GITHUB),
        );
        if info.accounts.is_none() {
            col = col.child(div().text_color(theme.muted_foreground).child(s::LOADING));
        } else if list.is_empty() {
            col = col.child(div().child(s::ACCTS_NONE));
        }
        for (i, a) in list.into_iter().enumerate() {
            let (state, color) = match a.state {
                SigninState::SignedIn => (s::ACCTS_SIGNED_IN, theme.green),
                SigninState::Expired => (s::ACCTS_EXPIRED, theme.red),
            };
            let where_ = if a.config_dir.is_some() {
                s::ACCTS_APP_FOLDER
            } else {
                s::ACCTS_YOUR_GH
            };
            let acct = a.clone();
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(IconName::User).small())
                    .child(clip(("acct-login", i), format!("@{}", a.login)).flex_1())
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(where_),
                    )
                    .child(div().text_xs().text_color(color).child(state))
                    .child(crate::ui::toolbar::pointer(
                        Button::new(("acct-out", i))
                            .xsmall()
                            .label(s::ACCTS_SIGN_OUT)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.sign_out_github(acct.clone(), w, cx)
                            }))
                            .map(crate::ui::size::small),
                        true,
                    )),
            );
        }
        let out_open = info.diy == Some(Action::SignOut);
        col = col.child(
            div().flex().child(crate::ui::toolbar::pointer(
                Button::new("acct-out-diy")
                    .xsmall()
                    .ghost()
                    .label(s::ACCTS_SIGN_OUT_DIY)
                    .when(out_open, |b| b.outline())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.accounts_info.diy = (!out_open).then_some(Action::SignOut);
                        cx.notify();
                    }))
                    .map(crate::ui::size::small),
                true,
            )),
        );
        // Git.
        let helpers = if git.helpers.is_empty() {
            s::ACCTS_NO_HELPER.to_string()
        } else {
            git.helpers.join(", ")
        };
        col = col
            .child(
                div()
                    .pt_1()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(s::ACCTS_GIT),
            )
            .child(
                div()
                    .text_sm()
                    .child(format!("{} {helpers}", s::ACCTS_HELPER)),
            )
            .child(div().text_sm().child(if git.uses_gh() {
                s::ACCTS_GIT_USES_GH
            } else {
                s::ACCTS_GIT_NOT_GH
            }));
        // Actions.
        let action = |id: &'static str,
                      icon: IconName,
                      label: &'static str,
                      act: Action,
                      cx: &mut Context<Self>| {
            let open = info.diy == Some(act);
            div()
                .flex()
                .gap_1()
                .child(crate::ui::toolbar::pointer(
                    Button::new(id)
                        .small()
                        .icon(icon)
                        .label(label)
                        .primary()
                        .on_click(cx.listener(move |this, _, w, cx| match act {
                            Action::SignIn => this.sign_in_github(false, w, cx),
                            Action::AddAccount => this.sign_in_github(true, w, cx),
                            Action::GitUsesGh => this.use_gh_for_git(w, cx),
                            Action::OtherHost => this.sign_in_other_host(w, cx),
                            Action::SignOut => {}
                        }))
                        .map(crate::ui::size::small),
                    true,
                ))
                .child(crate::ui::toolbar::pointer(
                    Button::new(SharedString::from(format!("{id}-diy")))
                        .small()
                        .ghost()
                        .label(s::ACCTS_DIY)
                        .when(open, |b| b.outline())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.accounts_info.diy = if open { None } else { Some(act) };
                            cx.notify();
                        }))
                        .map(crate::ui::size::small),
                    true,
                ))
        };
        let mut buttons = div().flex().flex_wrap().gap_2().pt_1();
        if !any_signed_in {
            buttons = buttons.child(action(
                "acct-signin",
                IconName::LogIn,
                s::ACCTS_SIGN_IN,
                Action::SignIn,
                cx,
            ));
        }
        buttons = buttons.child(action(
            "acct-add",
            IconName::UserPlus,
            s::ACCTS_ADD,
            Action::AddAccount,
            cx,
        ));
        if !git.uses_gh() {
            buttons = buttons.child(action(
                "acct-git-gh",
                IconName::KeyRound,
                s::ACCTS_GIT_GH,
                Action::GitUsesGh,
                cx,
            ));
        }
        if git.has_gcm() {
            buttons = buttons.child(action(
                "acct-other",
                IconName::Globe,
                s::ACCTS_OTHER,
                Action::OtherHost,
                cx,
            ));
        }
        col = col.child(buttons);
        if !git.has_gcm() {
            col = col.child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(s::ACCTS_OTHER_STEPS),
            );
        }
        if let Some(act) = info.diy {
            let lines = signin::diy_commands(os, act, &gh, &extra_dir);
            let all = lines.join("\n");
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(s::ACCTS_DIY_INTRO),
                    )
                    .children(lines.into_iter().enumerate().map(|(i, l)| {
                        div()
                            .id(("diy-line", i))
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .child(l)
                    }))
                    .child(
                        div().flex().child(crate::ui::toolbar::pointer(
                            Button::new("diy-copy")
                                .xsmall()
                                .icon(IconName::Copy)
                                .label(s::COPY_COMMAND)
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(all.clone()))
                                })
                                .map(crate::ui::size::small),
                            true,
                        )),
                    ),
            );
        }
        match &info.note {
            Some(Ok(t)) => {
                col = col.child(div().text_sm().text_color(theme.green).child(t.clone()))
            }
            Some(Err(e)) => {
                col = col.child(div().text_sm().text_color(theme.danger).child(e.clone()))
            }
            None => {}
        }
        col.child(self.render_token_guide(cx)).into_any_element()
    }
}
