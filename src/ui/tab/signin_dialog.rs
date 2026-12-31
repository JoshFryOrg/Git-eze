//! The "Sign in to GitHub" dialog (phase 18b, the simplicity plan's S1): one question per
//! screen, Back and Next, Enter for Next and Escape for Cancel. Paste a token (the default) or
//! gh's browser sign-in; then, without being asked, the account folder is made, this repository's
//! git is pointed at it (the guarded repo-local helper), the account is chosen for the repository
//! and the status check runs. A problem shows as one line with one Fix button; folder paths and
//! where gh keeps the token sit behind a closed "Details". Pure parts in `github::signin_flow`,
//! `github::token_login` and `github::permissions`. The token is never kept: the field is emptied
//! the moment Sign in is pressed and the string handed to gh on standard input, then wiped.

use std::path::PathBuf;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::Dialog;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::radio::{Radio, RadioGroup};

use super::*;
use crate::app::settings::GhAccount;
use crate::forge::github::accounts;
use crate::forge::github::permissions::{self, Access, Feature, Refusal};
use crate::forge::github::signin_flow::{self as flow, Problem, Screen, Way};
use crate::forge::github::token_login::{self as tl, Store};
use crate::git::runner::Progress;
use crate::ui::icons;
use crate::ui::zoom::px;

/// What to carry on with once signed in (the moment of need that opened the dialog).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum After {
    /// Retry only a push that actually failed authentication.
    Push {
        force: bool,
    },
    Fetch,
    Pull(crate::git::branch_ops::PullMode),
    Clone(Box<super::signin_git::CloneAsk>),
    PullRequest {
        branch: String,
    },
    /// Read GitHub again (the GitHub sections in the sidebar).
    GitHub,
    /// Back to "Publish this repository", on its name screen.
    Publish,
}

/// The dialog's state, on the workspace while it is open.
#[derive(Clone, Default)]
pub(super) struct SignInFlow {
    pub screen: Screen,
    pub way: Way,
    pub features: Vec<Feature>,
    pub input: Option<Entity<InputState>>,
    /// The first screen's main button (Next, or Install), which has the keyboard at the start.
    pub next: Option<FocusHandle>,
    /// `None`: still looking for gh.
    pub gh_found: Option<bool>,
    pub folder: Option<PathBuf>,
    pub busy: bool,
    /// The browser sign-in running (cancel kills gh).
    pub progress: Option<Progress>,
    pub code: Option<String>,
    pub code_url: Option<String>,
    pub login: Option<String>,
    pub store: Option<Store>,
    pub problem: Option<Problem>,
    pub error: Option<String>,
    /// gh's own words for the last failed sign-in, shown only under Details.
    pub raw_error: Option<String>,
    pub note: Option<String>,
    pub details: bool,
    pub then: Option<After>,
    /// The provider signed in to (origin's when it has accounts, else GitHub).
    pub kind: crate::forge::ForgeKind,
    /// Its host, for a self-hosted server's token page.
    pub host: Option<String>,
    /// The saved login git itself would use, when the remote is HTTPS (`signin_git`).
    pub git: Option<super::signin_git::GitLogin>,
}

/// The checklist label of each feature.
fn feature_label(f: Feature) -> &'static str {
    match f {
        Feature::Browse => s::TOK_FEATURE_BROWSE.get(),
        Feature::Push => s::TOK_FEATURE_PUSH.get(),
        Feature::ViewPulls => s::TOK_FEATURE_VIEW_PRS.get(),
        Feature::WritePulls => s::TOK_FEATURE_WRITE_PRS.get(),
        Feature::ReadIssues => s::TOK_FEATURE_READ_ISSUES.get(),
        Feature::WriteIssues => s::TOK_FEATURE_WRITE_ISSUES.get(),
        Feature::Checks => s::TOK_FEATURE_CHECKS.get(),
        Feature::Runs => s::TOK_FEATURE_RUNS.get(),
        Feature::Updates => s::TOK_FEATURE_UPDATES.get(),
    }
}

/// The permissions summary on one line: "Contents, Pull requests (read and write)".
pub(super) fn summary_line(features: &[Feature]) -> String {
    let parts: Vec<String> = flow::summary(features)
        .into_iter()
        .map(|(names, a)| {
            let how = match a {
                Access::ReadWrite => s::SI_READ_WRITE,
                Access::Read => s::SI_READ,
            };
            format!("{names} ({how})")
        })
        .collect();
    if parts.is_empty() {
        s::SI_NOTHING.into()
    } else {
        parts.join("; ")
    }
}

/// A refused write in plain words, with the permission it needs and the token page; `None` when
/// `stderr` is not a permission refusal (shown as git's or gh's own text then).
pub(super) fn refusal_text(command: &str, stderr: &str) -> Option<String> {
    let r = permissions::refusal_of(command, stderr)?;
    let what = match r {
        Refusal::Push => s::TOK_REFUSED_PUSH.get(),
        Refusal::PullRequest => s::TOK_REFUSED_PR.get(),
        Refusal::Issue => s::TOK_REFUSED_ISSUE.get(),
        Refusal::Run => s::TOK_REFUSED_RUN.get(),
        Refusal::Other => "",
    };
    let first = match r.needs() {
        Some((p, a)) => crate::msg!(
            "tok-refused-read-only-what",
            what,
            provider = p.name(),
            permission = a.name()
        ),
        None => s::TOK_REFUSED_OTHER.to_string(),
    };
    Some(crate::msg!(
        "tok-refused-fix-page",
        first,
        page = tl::TOKEN_PAGE_URL
    ))
}

/// A regular button: the shared size token.
fn regular_button(id: impl Into<ElementId>, label: &'static str) -> Button {
    crate::ui::button::secondary(id, crate::ui::button::Size::Regular).label(label)
}

impl Tab {
    /// Whether a push or the provider panel should ask to sign in first: the repository is on a
    /// provider with token sign-in, its CLI has no account for that host anywhere and none is
    /// chosen for it.
    pub(super) fn needs_sign_in(&self, cx: &App) -> bool {
        let Some(st) = self.repo.as_ref() else {
            return false;
        };
        st.forge.kind.capabilities().token_signin
            && !st.forge.repo.is_empty()
            && self.settings.repo(&st.repo.root).gh_account.is_none()
            && self.repo_accounts(cx).is_some_and(|l| l.is_empty())
    }

    /// Opens the dialog ("Add account…", Accounts, the palette, or a push or the GitHub panel with
    /// no account, carried on with `then` once signed in).
    pub(super) fn open_sign_in(
        &mut self,
        then: Option<After>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(s::TOK_PASTE_HINT)
        });
        cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, w, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.signin_next(w, cx);
            }
        })
        .detach();
        let has_github = self.repo.as_ref().is_some_and(|s| s.github_repo.is_some());
        let folder = self.signin_folder();
        // The provider origin uses, when it has a token sign-in; else GitHub, as before.
        let (kind, host) = match self.repo.as_ref().map(|s| &s.forge) {
            Some(f) if f.kind.capabilities().token_signin => {
                (f.kind, crate::forge::signin::signin_host(f))
            }
            _ => (crate::forge::ForgeKind::GitHub, None),
        };
        // git itself was refused: only GitHub's gh also signs git in, so elsewhere git keeps it.
        let keep_in_git = match &then {
            Some(After::Clone(_)) => true,
            Some(After::Push { .. } | After::Fetch | After::Pull(_)) => self
                .repo
                .as_ref()
                .is_some_and(|s| s.forge.kind != crate::forge::ForgeKind::GitHub),
            _ => false,
        };
        let way = if kind.capabilities().browser_signin {
            Way::default()
        } else {
            Way::Token
        };
        let next = cx.focus_handle();
        let mut flow = SignInFlow {
            git: Some(super::signin_git::GitLogin::new(window, cx)),
            kind,
            host,
            way,
            features: flow::suggested_features(has_github || self.repo.is_none()),
            input: Some(input),
            next: Some(next.clone()),
            folder,
            then,
            ..Default::default()
        };
        if keep_in_git {
            flow.keep_in_git();
        }
        self.signin_flow = Some(flow);
        self.signin_read_git(window, cx);
        self.signin_check_gh(cx);
        let weak = cx.entity().downgrade();
        let (ok, cancel) = (weak.clone(), weak.clone());
        window.open_dialog(cx, move |dialog, window, cx| {
            let (ok, cancel) = (ok.clone(), cancel.clone());
            let dialog = dialog
                .title(s::SI_TITLE)
                .w(px(500.))
                .on_ok(move |_, w, cx| {
                    let _ = ok.update(cx, |this, cx| this.signin_next(w, cx));
                    false
                })
                .on_cancel(move |_, _, cx| {
                    let _ = cancel.update(cx, |this, cx| this.signin_closed(cx));
                    true
                });
            match weak.upgrade() {
                Some(ws) => ws.update(cx, |this, cx| this.render_sign_in(dialog, window, cx)),
                None => dialog,
            }
        });
        // After opening, which takes the focus: left alone, it goes to Cancel, and Enter closed
        // the dialog instead of going on.
        window.focus(&next, cx);
    }

    /// The folder this sign-in goes to: the repository's chosen app folder, else a fresh one.
    fn signin_folder(&self) -> Option<PathBuf> {
        let chosen = self
            .repo
            .as_ref()
            .and_then(|st| self.settings.repo(&st.repo.root).gh_account)
            .and_then(|a| a.config_dir);
        chosen.or_else(|| crate::app::settings::data_dir().map(|d| accounts::next_dir(&d)))
    }

    fn flow(&mut self) -> Option<&mut SignInFlow> {
        self.signin_flow.as_mut()
    }

    /// Looks for gh quietly; the first screen is the choice, or the install screen.
    fn signin_check_gh(&mut self, cx: &mut Context<Self>) {
        match self.flow() {
            Some(f) if f.through_cli() => f.gh_found = None,
            _ => return,
        }
        let kind = self
            .signin_flow
            .as_ref()
            .map_or_else(Default::default, |f| f.kind);
        let (gh, log) = (self.settings.forge_program(kind), self.log.clone());
        cx.spawn(async move |this, cx| {
            let found = async move { crate::forge::signin::cli_found(kind, &gh, &log).await }.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(f) = this.flow().filter(|f| f.through_cli()) {
                    f.gh_found = Some(found);
                    if matches!(f.screen, Screen::Choose | Screen::NeedGh) {
                        f.screen = Screen::first(found);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn signin_go(&mut self, to: Screen, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.flow() else {
            return;
        };
        f.screen = to;
        f.error = None;
        f.note = None;
        let input = f.input.clone();
        match to {
            Screen::Token => {
                if let Some(i) = input {
                    i.update(cx, |i, cx| i.focus(w, cx));
                }
            }
            Screen::Browser => self.signin_browser(w, cx),
            _ => {}
        }
        cx.notify();
    }

    /// Next (Enter): the next screen, Sign in on the token screen, or close on Done.
    pub(super) fn signin_next(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.signin_flow.clone() else {
            return;
        };
        if f.busy {
            return;
        }
        match f.screen {
            Screen::Token => self.signin_paste(w, cx),
            Screen::Done => {
                w.close_dialog(cx);
                self.signin_closed(cx);
            }
            Screen::NeedGh => self.signin_check_gh(cx),
            Screen::Browser => {}
            Screen::GitLogin => self.signin_git_save(w, cx),
            Screen::Choose if !f.through_cli() => self.signin_go(Screen::GitLogin, w, cx),
            s => {
                if let Some(to) = s.next(f.way) {
                    self.signin_go(to, w, cx);
                }
            }
        }
    }

    fn signin_back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.signin_flow.clone() else {
            return;
        };
        if let Some(p) = &f.progress {
            p.cancel();
        }
        if let Some(to) = f.screen.back() {
            if let Some(g) = self.flow() {
                g.progress = None;
                g.busy = false;
                g.code = None;
                g.code_url = None;
            }
            self.signin_go(to, w, cx);
        }
    }

    /// The dialog closed (Cancel, Escape or Done): a browser sign-in still running is stopped.
    fn signin_closed(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.signin_flow.take().and_then(|f| f.progress) {
            p.cancel();
        }
        cx.notify();
    }

    /// Sign in with the pasted token: the field is emptied at once, the text handed to gh on
    /// standard input off the UI thread, then the rest happens by itself.
    fn signin_paste(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.signin_flow.clone() else {
            return;
        };
        let (Some(input), Some(folder)) = (f.input, f.folder) else {
            return;
        };
        let token = input.read(cx).value().to_string();
        input.update(cx, |i, cx| i.set_value("", w, cx));
        if token.trim().is_empty() {
            if let Some(g) = self.flow() {
                g.error = Some(s::TOK_EMPTY.into());
            }
            cx.notify();
            return;
        }
        let (kind, host) = (f.kind, f.host.clone());
        let (gh, log) = (self.settings.forge_program(kind), self.log.clone());
        if let Some(g) = self.flow() {
            g.busy = true;
            g.error = None;
            g.raw_error = None;
        }
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let r = async move {
                crate::forge::signin::paste_login(kind, &gh, &log, &folder, host.as_deref(), token)
                    .await
            }
            .await;
            let _ = this.update_in(cx, |this, w, cx| this.signin_signed_in(r, w, cx));
        })
        .detach();
    }

    /// gh's browser sign-in without a terminal: the one-time code is read from gh's output as it
    /// arrives, and the page opens in the browser.
    fn signin_browser(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.signin_flow.as_ref().and_then(|f| f.folder.clone()) else {
            return;
        };
        let progress = Progress::default();
        if let Some(g) = self.flow() {
            g.busy = true;
            g.progress = Some(progress.clone());
            g.code = None;
            g.code_url = None;
        }
        let (gh, log) = (self.settings.gh(), self.log.clone());
        let watch = progress.clone();
        cx.spawn(async move |this, cx| {
            let mut opened = false;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let (code, url) = flow::device_prompt(&watch.text());
                let alive = this.update(cx, |this, cx| {
                    let Some(f) = this.flow() else {
                        return false;
                    };
                    if f.progress.is_none() || !f.busy {
                        return false;
                    }
                    if f.code.is_none() && code.is_some() {
                        f.code = code;
                        f.code_url = url.clone();
                        cx.notify();
                    }
                    true
                });
                if !matches!(alive, Ok(true)) || watch.is_cancelled() {
                    break;
                }
                if !opened && let Some(u) = url {
                    opened = true;
                    let _ = this.update(cx, |_, cx| cx.open_url(&u));
                }
            }
        })
        .detach();
        cx.spawn_in(w, async move |this, cx| {
            let r = async move { tl::browser_login(&gh, &log, &folder, &progress).await }.await;
            let _ = this.update_in(cx, |this, w, cx| {
                if matches!(r, Err(GitError::Cancelled)) {
                    return;
                }
                this.signin_signed_in(r, w, cx)
            });
        })
        .detach();
    }

    /// gh is signed in (or refused): point git here at the account, choose it for this
    /// repository and check, all without being asked.
    fn signin_signed_in(
        &mut self,
        r: Result<(), GitError>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(f) = self.signin_flow.clone() else {
            return;
        };
        if let Err(e) = r {
            if let Some(g) = self.flow() {
                g.busy = false;
                g.progress = None;
                // Plain words on screen; gh's own message (HTTP codes, `gh auth` commands) under
                // Details.
                g.error = Some(
                    if g.screen == Screen::Token {
                        s::SI_TOKEN_REFUSED
                    } else {
                        s::SI_PROBLEM_NONE
                    }
                    .into(),
                );
                g.raw_error = Some(branches::error_text(&e));
            }
            cx.notify();
            return;
        }
        let Some(folder) = f.folder.clone() else {
            return;
        };
        if f.kind != crate::forge::ForgeKind::GitHub {
            self.signin_finish_other(f.kind, f.host.clone(), folder, w, cx);
            return;
        }
        let (gh, log) = (self.settings.gh(), self.log.clone());
        let git = self.repo.as_ref().map(|s| s.repo.git.clone());
        cx.spawn_in(w, async move |this, cx| {
            let dir = folder.clone();
            // Point git here at the account, then read it back.
            let helper = match git {
                None => None,
                Some(g) => Some(
                    async {
                        tl::use_account_for_git(&g, &gh, &dir).await?;
                        if tl::helper_is_set(&tl::local_helpers(&g).await, &gh, &dir) {
                            Ok(())
                        } else {
                            Err(GitError::Other(s::SI_HELPER_NOT_SET.into()))
                        }
                    }
                    .await,
                ),
            }
            .transpose();
            let status = tl::check(&gh, &log, Some(&dir)).await;
            let _ = this.update_in(cx, |this, w, cx| {
                this.signin_finish(folder, status, helper.map(|_| ()), w, cx)
            });
        })
        .detach();
    }

    fn signin_finish(
        &mut self,
        folder: PathBuf,
        status: Result<Vec<tl::Status>, GitError>,
        helper: Result<(), GitError>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let list = status.unwrap_or_default();
        let login = list.first().map(|a| a.login.clone());
        let mut found = tl::findings(&list, None);
        if let Some(st) = self.repo.as_ref()
            && let Some(l) = &login
        {
            let root = st.repo.root.clone();
            let pick = GhAccount {
                login: l.clone(),
                config_dir: Some(folder),
            };
            app_state::update_settings(cx, |st| {
                st.update_repo(&root, |p| p.gh_account = Some(pick))
            });
            self.settings = app_state::settings(cx).clone();
            if let Some(st) = self.repo.as_mut() {
                st.github = Default::default();
            }
            self.refresh_github(true, cx);
        }
        found.retain(|f| !matches!(f, tl::Finding::UnexpectedAccount { .. }));
        let problem = flow::problem(&found);
        let then = self.signin_flow.as_ref().and_then(|f| f.then.clone());
        if let Some(g) = self.flow() {
            g.busy = false;
            g.progress = None;
            g.login = login;
            g.store = list.first().map(|a| a.store.clone());
            g.problem = problem.clone();
            g.error = helper.err().map(|e| branches::error_text(&e));
            g.screen = Screen::Done;
            g.then = None;
        }
        app_state::read_gh_accounts(cx);
        self.read_accounts_info(cx);
        cx.notify();
        // Carry on with what opened the dialog (the push, the pull request).
        if problem.is_none()
            && let Some(then) = then
        {
            self.signin_carry_on(then, w, cx);
        }
    }

    /// After a sign-in to a provider other than GitHub: read who it is through the provider's
    /// CLI in the new folder, choose that account for this repository, and carry on.
    fn signin_finish_other(
        &mut self,
        kind: crate::forge::ForgeKind,
        host: Option<String>,
        folder: PathBuf,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (program, log) = (self.settings.forge_program(kind), self.log.clone());
        cx.spawn_in(w, async move |this, cx| {
            let dir = folder.clone();
            let login = async move {
                crate::forge::signin::signed_in_login(kind, &program, &log, &dir, host.as_deref())
                    .await
            }
            .await;
            let _ = this.update_in(cx, |this, w, cx| {
                let then = this.signin_flow.as_ref().and_then(|f| f.then.clone());
                if let (Some(st), Some(l)) = (this.repo.as_ref(), login.as_ref()) {
                    let root = st.repo.root.clone();
                    let pick = GhAccount {
                        login: l.clone(),
                        config_dir: Some(folder),
                    };
                    app_state::update_settings(cx, |st| {
                        st.update_repo(&root, |p| p.gh_account = Some(pick))
                    });
                    this.settings = app_state::settings(cx).clone();
                    this.refresh_github(true, cx);
                }
                let ok = login.is_some();
                if let Some(g) = this.flow() {
                    g.busy = false;
                    g.login = login;
                    g.problem = (!ok).then_some(Problem::NotSignedIn);
                    g.screen = Screen::Done;
                    g.then = None;
                }
                cx.notify();
                if ok && let Some(After::PullRequest { branch }) = then {
                    this.start_pull_request(branch, w, cx);
                }
            });
        })
        .detach();
    }

    /// The single Fix for the problem shown.
    fn signin_fix(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(problem) = self.signin_flow.as_ref().and_then(|f| f.problem.clone()) else {
            return;
        };
        match problem {
            Problem::PlainText | Problem::NotSignedIn => {
                if let Some(g) = self.flow() {
                    g.problem = None;
                    g.login = None;
                }
                self.signin_go(Screen::Choose, w, cx);
            }
            Problem::OtherAccount(login) => {
                let dir = self.signin_flow.as_ref().and_then(|f| f.folder.clone());
                self.switch_account(
                    accounts::Account {
                        kind: crate::forge::ForgeKind::GitHub,
                        login,
                        host: None,
                        config_dir: dir,
                    },
                    cx,
                );
                if let Some(g) = self.flow() {
                    g.problem = None;
                }
            }
            Problem::Environment(_) => {}
        }
        cx.notify();
    }

    /// Install gh: winget or Homebrew in a terminal, else the command copied.
    fn signin_install(&mut self, cx: &mut Context<Self>) {
        let os = tl::Os::current(std::env::consts::OS);
        let note = match tl::install_argv(os) {
            Some(argv) => {
                let log = self.log.clone();
                cx.spawn(async move |_, _| {
                    let _ = accounts::start_in_terminal(&argv, None, &log).await;
                })
                .detach();
                s::SI_INSTALL_STARTED
            }
            None => {
                let cmd = tl::install_commands(os)[0].1;
                cx.write_to_clipboard(ClipboardItem::new_string(cmd.into()));
                s::SI_INSTALL_COPIED
            }
        };
        if let Some(g) = self.flow() {
            g.note = Some(note.into());
        }
        cx.notify();
    }

    fn signin_set_features(&mut self, list: Vec<Feature>, cx: &mut Context<Self>) {
        if let Some(g) = self.flow() {
            g.features = list;
        }
        cx.notify();
    }

    fn signin_toggle(&mut self, f: Feature, on: bool, cx: &mut Context<Self>) {
        if let Some(g) = self.flow() {
            g.features.retain(|x| *x != f);
            if on {
                g.features.push(f);
            }
        }
        cx.notify();
    }

    /// The dialog's body and footer for the current screen.
    fn render_sign_in(
        &mut self,
        dialog: Dialog,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Dialog {
        let Some(f) = self.signin_flow.clone() else {
            return dialog;
        };
        let dialog = dialog.title(f.title());
        let theme = cx.theme().clone();
        let has_repo = self.repo.is_some();
        let muted = |t: String| div().text_sm().text_color(theme.muted_foreground).child(t);
        let row = || div().flex().flex_wrap().items_center().gap(rems(0.5));
        let mut body = div().flex().flex_col().gap(rems(0.75)).w_full();
        let mut details: Vec<String> = Vec::new();
        let back = regular_button("si-back", s::SI_BACK.get())
            .on_click(cx.listener(|this, _, w, cx| this.signin_back(w, cx)));
        let cancel =
            regular_button("si-cancel", s::CANCEL.get()).on_click(cx.listener(|this, _, w, cx| {
                w.close_dialog(cx);
                this.signin_closed(cx);
            }));
        let next = |label: &'static str, enabled: bool, cx: &mut Context<Self>| {
            crate::ui::button::primary("si-next", crate::ui::button::Size::Regular)
                .when_some(f.next.as_ref(), |b, next| b.track_focus(next))
                .label(label)
                .disabled(!enabled)
                .on_click(cx.listener(|this, _, w, cx| this.signin_next(w, cx)))
        };
        let mut footer = crate::ui::pattern::dialog_footer();
        match f.screen {
            Screen::NeedGh => {
                body = body.child(div().child(s::SI_NEED_GH)).child(
                    row()
                        .child(
                            crate::ui::button::primary(
                                "si-install",
                                crate::ui::button::Size::Regular,
                            )
                            .when_some(f.next.as_ref(), |b, next| b.track_focus(next))
                            .label(s::SI_INSTALL)
                            .icon(icons::DOWNLOAD)
                            .on_click(cx.listener(|this, _, _, cx| this.signin_install(cx))),
                        )
                        .child(
                            regular_button(
                                "si-recheck",
                                if f.gh_found.is_none() {
                                    s::SI_CHECKING.get()
                                } else {
                                    s::SI_CHECK_AGAIN.get()
                                },
                            )
                            .icon(icons::REFRESH)
                            .on_click(cx.listener(|this, _, _, cx| this.signin_check_gh(cx))),
                        ),
                );
                body = body.children(self.render_without_gh(&f, cx));
                let os = tl::Os::current(std::env::consts::OS);
                details.push(crate::msg!(
                    "si-detail-install-os",
                    os = tl::install_commands(os)[0].1
                ));
                footer = footer.child(cancel);
            }
            Screen::Choose => {
                let ways = f.ways();
                let ix = ways.iter().position(|w| w.0 == f.way);
                let group = RadioGroup::vertical("si-way").children(
                    ways.iter()
                        .map(|(_, id, label)| Radio::new(*id).label(*label)),
                );
                body = body.child(group.selected_index(ix).on_click(cx.listener(
                    move |this, ix: &usize, _, cx| {
                        if let (Some(g), Some(w)) = (this.flow(), ways.get(*ix)) {
                            g.way = w.0;
                        }
                        cx.notify();
                    },
                )));
                if f.gh_found.is_none() {
                    body = body.child(muted(s::SI_CHECKING.into()));
                }
                footer = footer.child(cancel).child(next(
                    s::SI_NEXT.get(),
                    f.gh_found == Some(true),
                    cx,
                ));
            }
            Screen::Token => {
                let page = crate::forge::signin::token_page_url(f.kind, f.host.as_deref())
                    .unwrap_or_default();
                let (copy_page, open_page) = (page.clone(), page);
                body = body
                    .child(div().child(s::SI_TOKEN_LINE))
                    .child(
                        row()
                            .child(
                                regular_button("si-copy-link", s::TOK_COPY_LINK.get())
                                    .icon(icons::COPY)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy_page.clone(),
                                        ));
                                        if let Some(g) = this.flow() {
                                            g.note = Some(s::TOK_LINK_COPIED.into());
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                regular_button("si-open-page", s::SI_OPEN_TOKEN_PAGE.get())
                                    .icon(icons::OPEN_LINK)
                                    .on_click(move |_, _, cx| cx.open_url(&open_page)),
                            ),
                    )
                    .child(
                        row()
                            .child(div().flex_1().min_w_0().text_sm().child(format!(
                                "{} {}",
                                if has_repo {
                                    s::SI_NEEDS
                                } else {
                                    s::SI_NEEDS_NO_REPO
                                },
                                summary_line(&f.features)
                            )))
                            .child(
                                crate::ui::button::ghost(
                                    "si-change",
                                    crate::ui::button::Size::Small,
                                )
                                .label(s::SI_CHANGE)
                                .on_click(cx.listener(
                                    |this, _, w, cx| this.signin_go(Screen::Permissions, w, cx),
                                )),
                            ),
                    );
                if let Some(input) = &f.input {
                    body = body.child(
                        row().child(div().text_sm().child(s::SI_TOKEN)).child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(input).cleanable(true)),
                        ),
                    );
                }
                if let Some(d) = &f.folder {
                    details.push(crate::msg!("si-detail-folder-path", path = d.display()));
                }
                footer = footer.child(back).child(next(
                    if f.busy {
                        s::TOK_SIGNING_IN.get()
                    } else {
                        s::TOK_SIGN_IN.get()
                    },
                    !f.busy,
                    cx,
                ));
            }
            Screen::GitLogin => {
                body = body.child(self.render_git_login(&f, &mut details, cx));
                footer = footer.child(back).children(self.git_login_button(&f, cx));
            }
            Screen::Permissions => {
                body = body.child(div().child(s::SI_PERMS_TITLE)).child(
                    row()
                        .child(
                            crate::ui::button::secondary(
                                "si-preset-read",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::TOK_PRESET_READ)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.signin_set_features(permissions::READ_ONLY.to_vec(), cx)
                            })),
                        )
                        .child(
                            crate::ui::button::secondary(
                                "si-preset-rw",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::TOK_PRESET_RW)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.signin_set_features(permissions::READ_WRITE.to_vec(), cx)
                            })),
                        ),
                );
                let mut checks = div().flex().flex_col().gap(rems(0.35));
                for (i, feat) in permissions::FEATURES.into_iter().enumerate() {
                    checks = checks.child(
                        Checkbox::new(("si-feature", i))
                            .label(feature_label(feat))
                            .checked(f.features.contains(&feat))
                            .on_click(cx.listener(move |this, c: &bool, _, cx| {
                                this.signin_toggle(feat, *c, cx)
                            })),
                    );
                }
                let text = permissions::as_text(&permissions::minimum(&f.features));
                body = body
                    .child(checks)
                    .child(muted(summary_line(&f.features)))
                    .when(f.features.contains(&Feature::Checks), |d| {
                        d.child(muted(s::TOK_CHECKS_NOTE.into()))
                    })
                    .child(
                        row().child(
                            crate::ui::button::secondary(
                                "si-copy-perms",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::TOK_COPY_PERMS)
                            .icon(icons::COPY)
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                                    if let Some(g) = this.flow() {
                                        g.note = Some(s::TOK_PERMS_COPIED.into());
                                    }
                                    cx.notify();
                                },
                            )),
                        ),
                    );
                footer = footer.child(back).child(next(s::SI_NEXT.get(), true, cx));
            }
            Screen::Browser => {
                match &f.code {
                    Some(code) => {
                        let copy = code.clone();
                        let url = f.code_url.clone();
                        body = body
                            .child(div().child(s::SI_CODE))
                            .child(
                                row()
                                    .child(
                                        div()
                                            .id("si-code")
                                            .text_xl()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .font_family(theme.mono_font_family.clone())
                                            .child(code.clone()),
                                    )
                                    .child(
                                        crate::ui::button::secondary(
                                            "si-copy-code",
                                            crate::ui::button::Size::Small,
                                        )
                                        .label(s::SI_COPY_CODE)
                                        .icon(icons::COPY)
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    copy.clone(),
                                                ));
                                                if let Some(g) = this.flow() {
                                                    g.note = Some(s::SI_CODE_COPIED.into());
                                                }
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                    .when_some(url, |d, u| {
                                        d.child(
                                            crate::ui::button::secondary(
                                                "si-open-device",
                                                crate::ui::button::Size::Small,
                                            )
                                            .label(s::SI_OPEN_GITHUB)
                                            .icon(icons::OPEN_LINK)
                                            .on_click(move |_, _, cx| cx.open_url(&u)),
                                        )
                                    }),
                            )
                            .child(muted(s::SI_WAITING.into()));
                    }
                    None if f.busy => body = body.child(muted(s::SI_STARTING.into())),
                    None => {}
                }
                footer = footer.child(back).child(cancel);
            }
            Screen::Done => {
                if let Some(login) = &f.login {
                    let mut line = crate::msg!("si-signed-in-as-login", login);
                    if self.repo.is_some() && f.error.is_none() {
                        line = crate::msg!("si-pushes-use-line-login", line, login);
                    }
                    body = body.child(
                        row()
                            .child(icons::toolbar(icons::SIGNED_IN).text_color(theme.green))
                            .child(div().flex_1().min_w_0().child(line)),
                    );
                }
                if let Some(store) = &f.store {
                    let at = match store {
                        Store::Keyring => s::TOK_STORE_KEYRING.to_string(),
                        Store::PlainText(p) | Store::Environment(p) => p.clone(),
                    };
                    details.push(crate::msg!("si-detail-store-at", at));
                }
                if let Some(d) = &f.folder {
                    details.push(crate::msg!("si-detail-folder-path", path = d.display()));
                }
                footer = footer.child(next(s::SI_DONE.get(), true, cx));
            }
        }
        // One problem, one Fix.
        if let Some(p) = &f.problem {
            let (text, fix): (String, Option<String>) = match p {
                Problem::PlainText => (s::SI_PROBLEM_PLAIN.into(), Some(s::SI_FIX_AGAIN.into())),
                Problem::NotSignedIn => (s::SI_PROBLEM_NONE.into(), Some(s::SI_FIX_AGAIN.into())),
                Problem::OtherAccount(l) => (
                    s::SI_PROBLEM_OTHER.into(),
                    Some(crate::msg!("si-use-login", login = l)),
                ),
                Problem::Environment(n) => (crate::msg!("si-problem-env-n", n), None),
            };
            body = body.child(
                row()
                    .min_h(rems(crate::ui::layout::ROW_BUTTON_H))
                    .text_sm()
                    .text_color(theme.warning)
                    .child(icons::toolbar(icons::WARNING))
                    .child(div().flex_1().min_w_0().child(text))
                    .when_some(fix, |d, label| {
                        d.child(
                            crate::ui::button::in_row(crate::ui::button::secondary(
                                "si-fix",
                                crate::ui::button::Size::Small,
                            ))
                            .label(label)
                            .on_click(cx.listener(|this, _, w, cx| this.signin_fix(w, cx))),
                        )
                    }),
            );
        }
        if let Some(e) = &f.error {
            body = body.child(
                div()
                    .id("si-error")
                    .text_sm()
                    .text_color(theme.danger)
                    .child(e.clone()),
            );
        }
        if let Some(n) = &f.note {
            body = body.child(muted(n.clone()));
        }
        if let Some(raw) = &f.raw_error {
            details.push(raw.clone());
        }
        if !details.is_empty() {
            // In its own row so the column does not stretch it (a stretched button centres its
            // label, away from the left edge everything else keeps to).
            body = body.child(
                div().flex().child(
                    crate::ui::button::ghost("si-details", crate::ui::button::Size::Small)
                        .label(s::SI_DETAILS)
                        .icon(if f.details {
                            icons::DISCLOSURE_OPEN
                        } else {
                            icons::DISCLOSURE_CLOSED
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(g) = this.flow() {
                                g.details = !g.details;
                            }
                            cx.notify();
                        })),
                ),
            );
            if f.details {
                for (i, d) in details.into_iter().enumerate() {
                    body = body.child(
                        div()
                            .id(("si-detail", i))
                            .text_xs()
                            .font_family(theme.mono_font_family.clone())
                            .text_color(theme.muted_foreground)
                            .child(d),
                    );
                }
            }
        }
        dialog.child(body).footer(footer)
    }
}
