//! The SIGN-IN FOR THIS REPOSITORY section of the repository settings page (phase 13d, D15):
//! which GitHub account gh uses for this repository (shown only when there is more than one),
//! adding an account through `gh auth login` in a separate gh config folder, and, behind "Use a
//! different sign-in for this repository", the saved git login and commit identity written to the
//! repository's local config through the user's git. Nothing here reads a token or a password.

use gpui_kit::component::{Disableable as _, Sizable as _};

use super::branches::error_text;
use super::*;
use crate::app::settings::GhAccount;
use crate::github::accounts::{self, Account};
use crate::ui::zoom::px;

impl Workspace {
    // ---- The account switcher in the top bar (phase 13e) ------------------------------------

    /// The account this tab's repository uses, from the shared list (or the saved choice while
    /// the list is still being read).
    pub(super) fn shown_gh_account(&self, cx: &App) -> Option<Account> {
        let root = &self.repo.as_ref()?.repo.root;
        let chosen = self.settings.repo(root).gh_account;
        match cx.global::<app_state::AppState>().gh_accounts.as_deref() {
            Some(list) => accounts::shown_account(list, chosen.as_ref()),
            None => chosen.map(|c| Account {
                login: c.login,
                config_dir: c.config_dir,
            }),
        }
    }

    /// The top bar's account button: hidden without a repository or with only one account.
    pub(super) fn render_account_switcher(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list = cx.global::<app_state::AppState>().gh_accounts.as_deref()?;
        if self.repo.is_none() || !accounts::show_switcher(list) {
            return None;
        }
        let login = self.shown_gh_account(cx)?.login;
        Some(
            Button::new("account-switch")
                .label(format!("@{login} \u{25be}"))
                .tooltip(s::CMD_SWITCH_ACCOUNT)
                .on_click(cx.listener(|this, _, w, cx| this.open_account_switcher(w, cx)))
                .into_any_element(),
        )
    }

    /// Opens the switcher's list (also "Switch GitHub account" in the palette), reading the
    /// accounts again so one just signed in appears.
    pub(super) fn open_account_switcher(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.repo.is_none() {
            return;
        }
        app_state::read_gh_accounts(cx);
        self.open_palette(tools::PaletteKind::Accounts, w, cx);
    }

    /// The switcher's rows for this tab: every account, then "Add another GitHub account".
    pub(super) fn switcher_entries(&self, cx: &App) -> Vec<accounts::SwitcherEntry> {
        let chosen = self
            .repo
            .as_ref()
            .and_then(|st| self.settings.repo(&st.repo.root).gh_account);
        let list = cx
            .global::<app_state::AppState>()
            .gh_accounts
            .clone()
            .unwrap_or_default();
        accounts::switcher_entries(&list, chosen.as_ref())
    }

    /// Picks `account` for this tab's repository from the switcher: saved, GitHub read again
    /// as that account, and the terminals follow when that setting is on.
    pub(super) fn switch_account(&mut self, account: Account, cx: &mut Context<Self>) {
        let Some(root) = self.repo.as_ref().map(|s| s.repo.root.clone()) else {
            return;
        };
        let pick = GhAccount {
            login: account.login,
            config_dir: account.config_dir,
        };
        crate::ui::app_state::update_settings(cx, |st| {
            st.update_repo(&root, |p| p.gh_account = Some(pick))
        });
        if let Some(st) = self.repo.as_mut() {
            st.github = Default::default();
        }
        self.settings = crate::ui::app_state::settings(cx).clone();
        self.refresh_github(true, cx);
        self.follow_terminal_account(cx);
        cx.notify();
    }

    /// "Terminals follow the app's GitHub account": when on, runs `gh auth switch` in the user's
    /// own gh config to this tab's account (opening a repository, switching tabs, choosing in
    /// the switcher). Says so when that account is not signed in there.
    pub(crate) fn follow_terminal_account(&mut self, cx: &mut Context<Self>) {
        let enabled = app_state::settings(cx).terminals_follow_account;
        if !enabled {
            return;
        }
        let Some(login) = self.shown_gh_account(cx).map(|a| a.login) else {
            return;
        };
        let (gh, log) = (self.settings.gh(), self.log.clone());
        cx.spawn(async move |this, cx| {
            let who = login.clone();
            let r = cx
                .background_spawn(
                    async move { accounts::follow_terminals(&gh, &log, enabled, &who) },
                )
                .await;
            let _ = this.update(cx, |this, cx| {
                match r {
                    Ok(accounts::Follow::NotSignedIn) => {
                        this.op_notice = Some(format!(
                            "{login} {} gh auth login",
                            s::ACCT_FOLLOW_NOT_THERE
                        ))
                    }
                    Ok(_) => {}
                    Err(e) => this.op_error = Some(error_text(&e)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Reads the accounts across gh config folders and the repository's local sign-in settings.
    pub(super) fn read_accounts(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        let gh = self.settings.gh();
        let log = self.log.clone();
        cx.spawn(async move |this, cx| {
            let (list, signin) = cx
                .background_spawn(async move {
                    let data = crate::app::settings::data_dir();
                    (
                        accounts::list(&gh, &log, data.as_deref()),
                        repo.local_signin().ok(),
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(p) = this.repo_page.as_mut() {
                    p.accounts = Some(list);
                    p.signin = signin;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn choose_account(&mut self, choice: Option<Account>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.repo.as_ref().map(|s| s.repo.root.clone()) else {
            return;
        };
        let who = choice
            .as_ref()
            .map_or(s::ACCT_DEFAULT.to_string(), |a| a.login.clone());
        self.confirm(
            w,
            cx,
            s::ACCT_USE_TITLE,
            format!("{} {who}.", s::ACCT_USE_BODY),
            s::ACCT_USE_OK,
            move |this, _, cx| {
                let pick = choice.clone().map(|a| GhAccount {
                    login: a.login,
                    config_dir: a.config_dir,
                });
                crate::ui::app_state::update_settings(cx, |st| {
                    st.update_repo(&root, |p| p.gh_account = pick)
                });
                // Read GitHub again as the new account once the shared settings have arrived.
                if let Some(st) = this.repo.as_mut() {
                    st.github = Default::default();
                }
                this.settings = crate::ui::app_state::settings(cx).clone();
                this.refresh_github(true, cx);
                cx.notify();
            },
        );
    }

    pub(super) fn add_account(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.confirm(
            w,
            cx,
            s::ACCT_ADD_TITLE,
            s::ACCT_ADD_BODY.into(),
            s::ACCT_ADD_OK,
            |this, _, cx| {
                let Some(data) = crate::app::settings::data_dir() else {
                    return;
                };
                let gh = this.settings.gh();
                let log = this.log.clone();
                let dir = accounts::next_dir(&data);
                let hint = accounts::login_command_text(std::env::consts::OS, &gh, &dir);
                cx.spawn(async move |this, cx| {
                    let r = cx
                        .background_spawn(async move { accounts::start_login(&gh, &dir, &log) })
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        match this.repo_page.as_mut() {
                            Some(p) => p.login_hint = r.err().map(|_| hint),
                            // From the top bar's switcher: the command to copy, as a notice.
                            None => {
                                if r.is_err() {
                                    this.op_notice = Some(format!("{} {hint}", s::ACCT_RUN_THIS));
                                }
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            },
        );
    }

    fn prompt_git_login(&mut self, url: String, w: &mut Window, cx: &mut Context<Self>) {
        let (user, path) = self
            .repo_page
            .as_ref()
            .and_then(|p| p.signin.as_ref())
            .map(|si| (si.username.clone().unwrap_or_default(), si.use_http_path))
            .unwrap_or_default();
        self.prompt(
            w,
            cx,
            s::ACCT_GIT_TITLE,
            vec![
                (s::ACCT_GIT_FIELD, user),
                (
                    s::ACCT_GIT_PATH_FIELD,
                    if path { s::YES.into() } else { "no".into() },
                ),
            ],
            s::ACCT_GIT_OK,
            move |this, vals, w, cx| {
                let user = vals.first().cloned().unwrap_or_default();
                let path = vals
                    .get(1)
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case(s::YES));
                let url = url.clone();
                this.run_write(
                    w,
                    cx,
                    move |r| {
                        r.set_credential_login(&url, Some(&user), path)
                            .map_err(|e| error_text(&e))
                    },
                    |this, _, cx| this.read_accounts(cx),
                );
            },
        );
    }

    fn prompt_identity(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (name, email) = self
            .repo_page
            .as_ref()
            .and_then(|p| p.signin.as_ref())
            .map(|si| {
                (
                    si.user_name.clone().unwrap_or_default(),
                    si.user_email.clone().unwrap_or_default(),
                )
            })
            .unwrap_or_default();
        self.prompt(
            w,
            cx,
            s::ACCT_IDENTITY_TITLE,
            vec![(s::ACCT_NAME_FIELD, name), (s::ACCT_EMAIL_FIELD, email)],
            s::ACCT_GIT_OK,
            |this, vals, w, cx| {
                let name = vals.first().cloned().unwrap_or_default();
                let email = vals.get(1).cloned().unwrap_or_default();
                this.run_write(
                    w,
                    cx,
                    move |r| {
                        r.set_identity(Some(&name), Some(&email))
                            .map_err(|e| error_text(&e))
                    },
                    |this, _, cx| this.read_accounts(cx),
                );
            },
        );
    }

    fn clear_signin(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let url = self
            .repo_page
            .as_ref()
            .and_then(|p| p.signin.as_ref())
            .and_then(|si| si.credential_url.clone());
        self.confirm(
            w,
            cx,
            s::ACCT_CLEAR_TITLE,
            s::ACCT_CLEAR_BODY.into(),
            s::ACCT_CLEAR,
            move |this, w, cx| {
                if let Some(root) = this.repo.as_ref().map(|s| s.repo.root.clone()) {
                    crate::ui::app_state::update_settings(cx, |st| {
                        st.update_repo(&root, |p| p.gh_account = None)
                    });
                    this.settings = crate::ui::app_state::settings(cx).clone();
                }
                let url = url.clone();
                this.run_write(
                    w,
                    cx,
                    move |r| {
                        if let Some(u) = &url {
                            r.set_credential_login(u, None, false)
                                .map_err(|e| error_text(&e))?;
                        }
                        r.set_identity(None, None).map_err(|e| error_text(&e))
                    },
                    |this, _, cx| {
                        if let Some(st) = this.repo.as_mut() {
                            st.github = Default::default();
                        }
                        this.refresh_github(true, cx);
                        this.read_accounts(cx);
                    },
                );
            },
        );
    }

    pub(super) fn render_accounts_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let page = self.repo_page.as_ref().expect("page open");
        let chosen = self.settings.repo(&state.repo.root).gh_account;
        let list = page.accounts.clone().unwrap_or_default();
        let si = page.signin.clone().unwrap_or_default();
        let row = |k: &'static str| div().w(px(220.)).flex_none().child(k);
        let muted = |t: String| div().text_color(theme.muted_foreground).child(t);
        let mut col = div().flex().flex_col().gap_1().child(
            div()
                .pt_3()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(s::ACCT_SECTION),
        );

        // The GitHub account picker: only when there is a choice (or one was made).
        if accounts::show_picker(&list, chosen.is_some()) {
            let mut picks = div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(crate::ui::toolbar::pointer(
                    Button::new("acct-default")
                        .small()
                        .label(s::ACCT_DEFAULT)
                        .when(chosen.is_none(), |b| b.primary())
                        .on_click(cx.listener(|this, _, w, cx| this.choose_account(None, w, cx)))
                        .map(crate::ui::size::small),
                    true,
                ));
            for (i, a) in list.iter().enumerate() {
                let on = chosen.as_ref().is_some_and(|c| {
                    c.login.eq_ignore_ascii_case(&a.login) && c.config_dir == a.config_dir
                });
                let label = if a.config_dir.is_none() {
                    format!("{} {}", a.login, s::ACCT_YOUR_GH)
                } else {
                    a.login.clone()
                };
                let pick = a.clone();
                picks = picks.child(crate::ui::toolbar::pointer(
                    Button::new(("acct-pick", i))
                        .small()
                        .label(label)
                        .when(on, |b| b.primary())
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.choose_account(Some(pick.clone()), w, cx)
                        }))
                        .map(crate::ui::size::small),
                    true,
                ));
            }
            col = col.child(
                div()
                    .flex()
                    .gap_2()
                    .child(row(s::ACCT_GITHUB))
                    .child(picks.flex_1()),
            );
            if let Some(c) = &chosen
                && page.accounts.is_some()
                && !list
                    .iter()
                    .any(|a| a.login.eq_ignore_ascii_case(&c.login) && a.config_dir == c.config_dir)
            {
                col = col.child(muted(s::ACCT_CHOSEN_GONE.into()));
            }
        }

        let customised = chosen.is_some()
            || si.username.is_some()
            || si.use_http_path
            || si.user_name.is_some()
            || si.user_email.is_some();
        if !(page.signin_open || customised) {
            return col
                .child(
                    div().child(crate::ui::toolbar::pointer(
                        Button::new("acct-open")
                            .small()
                            .label(s::ACCT_DIFFERENT)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(p) = this.repo_page.as_mut() {
                                    p.signin_open = true;
                                }
                                cx.notify();
                            }))
                            .map(crate::ui::size::small),
                        true,
                    )),
                )
                .into_any_element();
        }

        // Adding a GitHub account.
        col = col.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(crate::ui::toolbar::pointer(
                    Button::new("acct-add")
                        .small()
                        .label(s::ACCT_ADD)
                        .on_click(cx.listener(|this, _, w, cx| this.add_account(w, cx)))
                        .map(crate::ui::size::small),
                    true,
                ))
                .child(crate::ui::toolbar::pointer(
                    Button::new("acct-recheck")
                        .small()
                        .label(s::ACCT_RECHECK)
                        .on_click(cx.listener(|this, _, _, cx| this.read_accounts(cx)))
                        .map(crate::ui::size::small),
                    true,
                )),
        );
        if let Some(h) = &page.login_hint {
            col = col
                .child(muted(s::ACCT_RUN_THIS.into()))
                .child(clip("acct-hint", h.clone()));
        }

        // Git sign-in: which saved login the credential helper picks here.
        col = col.child(
            div()
                .pt_1()
                .font_weight(FontWeight::SEMIBOLD)
                .child(s::ACCT_GIT_SIGNIN),
        );
        match si.credential_url.clone() {
            None => col = col.child(muted(s::ACCT_GIT_SSH.into())),
            Some(url) => {
                col = col
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(clip("acct-git-url", format!("{} {url}", s::ACCT_GIT_USER)))
                            .child(clip(
                                "acct-git-user",
                                si.username
                                    .clone()
                                    .unwrap_or_else(|| s::ACCT_GIT_NONE.into()),
                            )),
                    )
                    .when(si.use_http_path, |d| {
                        d.child(muted(s::ACCT_HTTP_PATH.into()))
                    })
                    .child(
                        div().child(crate::ui::toolbar::pointer(
                            Button::new("acct-git-set")
                                .small()
                                .label(s::ACCT_GIT_SET)
                                .disabled(self.busy)
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    this.prompt_git_login(url.clone(), w, cx)
                                }))
                                .map(crate::ui::size::small),
                            !(self.busy),
                        )),
                    );
            }
        }

        // Commit identity in the local config.
        let ident = match (&si.user_name, &si.user_email) {
            (None, None) => s::ACCT_IDENTITY_GLOBAL.to_string(),
            (n, e) => format!(
                "{} <{}>",
                n.clone().unwrap_or_default(),
                e.clone().unwrap_or_default()
            ),
        };
        col = col
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(row(s::ACCT_IDENTITY))
                    .child(clip("acct-ident", ident).flex_1()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(crate::ui::toolbar::pointer(
                        Button::new("acct-ident-set")
                            .small()
                            .label(s::ACCT_IDENTITY_SET)
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, w, cx| this.prompt_identity(w, cx)))
                            .map(crate::ui::size::small),
                        !(self.busy),
                    ))
                    .when(customised, |d| {
                        d.child(crate::ui::toolbar::pointer(
                            Button::new("acct-clear")
                                .small()
                                .danger()
                                .label(s::ACCT_CLEAR)
                                .disabled(self.busy)
                                .on_click(cx.listener(|this, _, w, cx| this.clear_signin(w, cx)))
                                .map(crate::ui::size::small),
                            !(self.busy),
                        ))
                    }),
            );
        col.into_any_element()
    }
}
