//! The SIGN-IN FOR THIS REPOSITORY section of the repository settings page (phase 13d, D15):
//! which GitHub account gh uses for this repository (shown only when there is more than one),
//! adding an account through `gh auth login` in a separate gh config folder, and, behind "Use a
//! different sign-in for this repository", the saved git login and commit identity written to the
//! repository's local config through the user's git. Nothing here reads a token or a password.

use super::branches::error_text;
use super::*;
use crate::app::settings::GhAccount;
use crate::forge::github::accounts::{self, Account};

impl Tab {
    // The account switcher in the top bar

    /// Origin's provider, for reading the accounts of every open repository's host.
    pub(crate) fn origin_remote(&self) -> Option<crate::forge::RemoteForge> {
        self.repo.as_ref().map(|s| s.forge.clone())
    }

    /// The accounts of the provider this tab's repository is on (GitHub's, GitLab's for its
    /// host, ...); `None` while still being read. Plain git has none.
    pub(super) fn repo_accounts(&self, cx: &App) -> Option<Vec<Account>> {
        let st = self.repo.as_ref()?;
        let state = cx.global::<app_state::AppState>();
        match st.forge.kind {
            crate::forge::ForgeKind::GitHub => state.gh_accounts.clone(),
            crate::forge::ForgeKind::Bitbucket | crate::forge::ForgeKind::Plain => Some(Vec::new()),
            kind => {
                // Unknown until this host (or organisation) has been asked.
                let key = crate::forge::accounts::account_key(&st.forge)?;
                if !state.forge_accounts_asked.contains(&key) {
                    return None;
                }
                let host = match kind {
                    crate::forge::ForgeKind::AzureDevOps => Some(key.as_str()),
                    _ => st.forge.host.as_deref(),
                };
                state.forge_accounts.as_deref().map(|l| {
                    crate::forge::accounts::for_host(
                        l,
                        kind,
                        host,
                        crate::forge::accounts::public_host(kind),
                    )
                })
            }
        }
    }

    /// The account this tab's repository uses, from the shared list (or the saved choice while
    /// the list is still being read).
    pub(super) fn shown_gh_account(&self, cx: &App) -> Option<Account> {
        let root = &self.repo.as_ref()?.repo.root;
        let chosen = self.settings.repo(root).gh_account;
        match self.repo_accounts(cx).as_deref() {
            Some(list) => accounts::shown_account(list, chosen.as_ref()),
            None => chosen.map(|c| Account {
                kind: crate::forge::ForgeKind::GitHub,
                login: c.login,
                host: None,
                config_dir: c.config_dir,
            }),
        }
    }

    /// The top bar's account button: hidden without a repository or with only one account.
    pub(super) fn render_account_switcher(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list = self.repo_accounts(cx)?;
        if !accounts::show_switcher(&list) {
            return None;
        }
        let login = self.shown_gh_account(cx)?.login;
        Some(
            crate::ui::button::secondary("account-switch", crate::ui::button::Size::Regular)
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
        let list = self.repo_accounts(cx).unwrap_or_default();
        let kind = self
            .repo
            .as_ref()
            .map_or_else(Default::default, |s| s.forge.kind);
        let off = crate::forge::accounts::add_refused(kind, &list);
        accounts::switcher_entries(&list, chosen.as_ref())
            .into_iter()
            .map(|e| match e {
                accounts::SwitcherEntry::Add if off => accounts::SwitcherEntry::AddOff,
                e => e,
            })
            .collect()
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
            let r = async move { accounts::follow_terminals(&gh, &log, enabled, &who).await }.await;
            let _ = this.update(cx, |this, cx| {
                match r {
                    Ok(accounts::Follow::NotSignedIn) => {
                        this.op_notice = Some(crate::msg!("acct-follow-not-there-login", login))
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
            let list = async move {
                let data = crate::app::settings::data_dir();
                accounts::list(&gh, &log, data.as_deref()).await
            }
            .await;
            let signin = repo.local_signin().await.ok();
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

    pub(super) fn prompt_git_login(&mut self, url: String, w: &mut Window, cx: &mut Context<Self>) {
        let (user, path) = self
            .repo_page
            .as_ref()
            .and_then(|p| p.signin.as_ref())
            .map(|si| (si.username.clone().unwrap_or_default(), si.use_http_path))
            .unwrap_or_default();
        self.prompt(
            w,
            cx,
            s::ACCT_GIT_TITLE.get(),
            vec![
                (s::ACCT_GIT_FIELD.get(), user),
                (
                    s::ACCT_GIT_PATH_FIELD.get(),
                    if path { s::YES.into() } else { "no".into() },
                ),
            ],
            s::ACCT_GIT_OK.get(),
            move |this, vals, w, cx| {
                let user = vals.first().cloned().unwrap_or_default();
                let path = vals
                    .get(1)
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case(s::YES.get()));
                let url = url.clone();
                this.doing(s::SAVING_SETTING, "");
                this.run_write(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            r.set_credential_login(&url, Some(&user), path)
                                .await
                                .map_err(|e| error_text(&e))
                        }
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

    pub(super) fn prompt_identity(&mut self, w: &mut Window, cx: &mut Context<Self>) {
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
            s::ACCT_IDENTITY_TITLE.get(),
            vec![
                (s::ACCT_NAME_FIELD.get(), name),
                (s::ACCT_EMAIL_FIELD.get(), email),
            ],
            s::ACCT_GIT_OK.get(),
            |this, vals, w, cx| {
                let name = vals.first().cloned().unwrap_or_default();
                let email = vals.get(1).cloned().unwrap_or_default();
                this.doing(s::SAVING_SETTING, "");
                this.run_write(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            r.set_identity(Some(&name), Some(&email))
                                .await
                                .map_err(|e| error_text(&e))
                        }
                    },
                    |this, _, cx| this.read_accounts(cx),
                );
            },
        );
    }

    pub(super) fn clear_signin(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let url = self
            .repo_page
            .as_ref()
            .and_then(|p| p.signin.as_ref())
            .and_then(|si| si.credential_url.clone());
        self.confirm(
            w,
            cx,
            s::ACCT_CLEAR_TITLE.get(),
            s::ACCT_CLEAR_BODY.into(),
            s::ACCT_CLEAR.get(),
            move |this, w, cx| {
                if let Some(root) = this.repo.as_ref().map(|s| s.repo.root.clone()) {
                    crate::ui::app_state::update_settings(cx, |st| {
                        st.update_repo(&root, |p| p.gh_account = None)
                    });
                    this.settings = crate::ui::app_state::settings(cx).clone();
                }
                let url = url.clone();
                this.doing(s::SAVING_SETTING, "");
                this.run_write(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            if let Some(u) = &url {
                                r.set_credential_login(u, None, false)
                                    .await
                                    .map_err(|e| error_text(&e))?;
                            }
                            r.set_identity(None, None).await.map_err(|e| error_text(&e))
                        }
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
}
