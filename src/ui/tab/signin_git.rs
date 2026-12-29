//! The sign-in dialog's screen for the login git itself uses: a name with a token (the default)
//! or a password, for any HTTPS remote. It is handed to the user's git to keep
//! (`git::saved_login`); the field is emptied the moment Sign in is pressed. When git has
//! nowhere to keep it, or the host takes tokens only, the screen says so and shows no field.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};

use super::signin_dialog::{After, SignInFlow};
use super::*;
use crate::forge::ForgeKind;
use crate::forge::github::signin_flow::{Screen, Way};
use crate::git::Runner;
use crate::git::large::CloneOptions;
use crate::git::saved_login::{self, Keeper, LoginError, Target};
use crate::secret::Secret;
use crate::ui::button::{self, Size};
use crate::ui::icons;

/// A clone the server refused for want of a sign-in, to start again after one.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct CloneAsk {
    pub url: String,
    pub dest: PathBuf,
    pub opts: CloneOptions,
}

impl std::fmt::Debug for CloneAsk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CloneAsk") // The address may hold a password.
    }
}

/// The screen's fields, and what was read about the remote and the user's git.
#[derive(Clone)]
pub(super) struct GitLogin {
    pub name: Entity<InputState>,
    pub password: Entity<InputState>,
    /// `None` while still being read; `Some(None)` when the remote is not HTTPS.
    pub found: Option<Option<(Target, Keeper)>>,
}

/// Why a login was not saved, in plain words.
fn refusal(e: &LoginError, token: bool) -> String {
    match e {
        LoginError::NoName => s::GL_NO_NAME.into(),
        LoginError::NoSecret if token => s::TOK_EMPTY.into(),
        LoginError::NoSecret => s::GL_NO_SECRET.into(),
        LoginError::BadText => s::GL_BAD_TEXT.into(),
        LoginError::AddressNames(user) => crate::msg!("gl-address-names-user", user),
        LoginError::Nobody => s::GL_NOBODY.into(),
        LoginError::NotKept => s::GL_NOT_KEPT.into(),
        LoginError::Refused => s::GL_REFUSED.into(),
        LoginError::Git(e) => branches::error_text(e),
    }
}

/// The command that sets git's own password store up on this system.
fn helper_command() -> &'static str {
    match std::env::consts::OS {
        "windows" => "git config --global credential.helper manager",
        "macos" => "git config --global credential.helper osxkeychain",
        _ => "git config --global credential.helper libsecret",
    }
}

impl GitLogin {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Tab>) -> Self {
        let field = |hidden: bool, hint: &'static str, window: &mut Window, cx: &mut App| {
            cx.new(|cx| InputState::new(window, cx).masked(hidden).placeholder(hint))
        };
        let name = field(false, s::GL_NAME_HINT.get(), window, cx);
        let password = field(true, "", window, cx);
        for input in [&name, &password] {
            cx.subscribe_in(input, window, |this, _, ev: &InputEvent, w, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.signin_next(w, cx);
                }
            })
            .detach();
        }
        Self {
            name,
            password,
            found: None,
        }
    }

    fn remote(&self) -> Option<&(Target, Keeper)> {
        self.found.as_ref()?.as_ref()
    }

    /// Whether the dialog can offer it: the remote is HTTPS.
    pub(super) fn offered(&self) -> bool {
        self.remote().is_some()
    }
}

impl SignInFlow {
    /// The host's own name for the title when this is not the GitHub sign-in.
    pub(super) fn title(&self) -> String {
        let host = self.git.as_ref().and_then(|g| g.remote());
        match (self.kind, host, &self.host) {
            (ForgeKind::GitHub, ..) => s::SI_TITLE.into(),
            (_, Some((t, _)), _) => crate::msg!("gl-title-host", host = t.host),
            (_, None, Some(h)) => crate::msg!("gl-title-host-only", host = h),
            _ => s::TOK_SIGN_IN.into(),
        }
    }

    /// The provider's own program takes the token; otherwise git keeps it.
    pub(super) fn through_cli(&self) -> bool {
        self.kind.capabilities().token_signin
    }

    /// The provider's program is left out of it: git keeps whatever is typed.
    pub(super) fn keep_in_git(&mut self) {
        self.kind = ForgeKind::Plain;
        self.gh_found = Some(true);
        self.way = Way::Token;
        self.screen = Screen::Choose;
    }

    /// The ways the first screen offers, a token always first.
    pub(super) fn ways(&self) -> Vec<(Way, &'static str, &'static str)> {
        let mut ways = vec![(Way::Token, "si-way-token", s::SI_WAY_TOKEN.get())];
        if self.kind.capabilities().browser_signin {
            ways.push((Way::Browser, "si-way-browser", s::SI_WAY_BROWSER.get()));
        }
        if !self.through_cli() || self.git.as_ref().is_some_and(|g| g.offered()) {
            ways.push((Way::Password, "si-way-password", s::GL_WAY_PASSWORD.get()));
        }
        ways
    }

    /// A password was chosen for a host that takes tokens only.
    fn password_refused(&self) -> bool {
        let tokens = |g: &GitLogin| g.remote().is_some_and(|(t, _)| t.tokens_only());
        self.way == Way::Password && self.git.as_ref().is_some_and(tokens)
    }
}

impl Tab {
    /// The runner a login is saved with: the repository's own, else one in no repository.
    fn login_runner(&self) -> Runner {
        match self.repo.as_ref() {
            Some(st) => st.repo.git.clone(),
            None => Runner::new(self.settings.git(), std::env::temp_dir(), self.log.clone()),
        }
    }

    /// Finds the HTTPS remote the open dialog is about, and who would keep a login for it.
    pub(super) fn signin_read_git(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let clone = match self.signin_flow.as_ref().and_then(|f| f.then.as_ref()) {
            Some(After::Clone(c)) => Some(c.url.clone()),
            _ => None,
        };
        let git = self.login_runner();
        let repo = self.repo.as_ref().map(|st| st.repo.clone());
        cx.spawn_in(w, async move |this, cx| {
            let (target, user) = match (clone, repo) {
                (Some(url), _) => (Target::new(&url, &url), None),
                (None, Some(repo)) => {
                    let t = repo.login_target().await;
                    let user = match &t {
                        Some(t) => repo.login_name(t).await,
                        None => None,
                    };
                    (t, user)
                }
                (None, None) => (None, None),
            };
            let found = match target {
                Some(t) => {
                    let keeper = saved_login::keeper(&git, &t).await;
                    Some((t, keeper))
                }
                None => None,
            };
            let _ = this.update_in(cx, |this, w, cx| {
                let Some(f) = this.signin_flow.as_mut() else {
                    return;
                };
                // gh's sign-in is for origin's host: another remote's login is git's own.
                let elsewhere = found.as_ref().is_some_and(|(t, _)| {
                    f.host
                        .as_ref()
                        .is_some_and(|h| !h.contains(t.host.as_str()))
                });
                if elsewhere && matches!(f.then, Some(After::Push { .. } | After::Pull(_))) {
                    f.keep_in_git();
                }
                if let Some(g) = f.git.as_mut() {
                    let user = user.or_else(|| found.as_ref().and_then(|(t, _)| t.user.clone()));
                    g.found = Some(found);
                    if let Some(user) = user {
                        g.name.update(cx, |i, cx| i.set_value(user, w, cx));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// After a fetch, pull, push or clone the server wanted a sign-in for: opens the dialog and
    /// carries on afterwards. `false` when it was not about signing in, or SSH was used.
    pub(super) fn signin_after_failure(
        &mut self,
        error: &str,
        then: After,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if error != s::ERR_SIGN_IN {
            return false;
        }
        if let After::Clone(c) = &then {
            if Target::new("", &c.url).is_none() {
                return false;
            }
            self.open_sign_in(Some(then), w, cx);
            return true;
        }
        let Some(repo) = self.repo.as_ref().map(|st| st.repo.clone()) else {
            return false;
        };
        let (root, needs) = (self.root(), self.needs_sign_in(cx));
        cx.spawn_in(w, async move |this, cx| {
            let https = repo.login_target().await.is_some();
            let _ = this.update_in(cx, |this, w, cx| {
                if this.root() != root {
                    return;
                }
                if https || needs {
                    this.open_sign_in(Some(then), w, cx);
                    if let Some(f) = this.signin_flow.as_mut() {
                        f.error = Some(s::GL_AGAIN.into());
                    }
                } else {
                    this.op_error = Some(s::ERR_SIGN_IN.into());
                }
                cx.notify();
            });
        })
        .detach();
        true
    }

    /// Goes on with what opened the dialog.
    pub(super) fn signin_carry_on(&mut self, then: After, w: &mut Window, cx: &mut Context<Self>) {
        match then {
            After::Push { force } => self.push(force, w, cx),
            After::Fetch => self.fetch(w, cx),
            After::Pull(mode) => self.pull(mode, w, cx),
            After::Clone(c) => {
                w.close_dialog(cx);
                self.signin_flow = None;
                self.start_clone(c.url, c.dest, c.opts, w, cx);
            }
            After::PullRequest { branch } => self.start_pull_request(branch, w, cx),
            After::GitHub => {}
            After::Publish => {
                w.close_dialog(cx);
                self.signin_flow = None;
                self.open_publish(true, w, cx);
            }
        }
    }

    /// Next on the git login screen: hands what was typed to git, tries it, and carries on.
    pub(super) fn signin_git_save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.signin_flow.clone() else {
            return;
        };
        if f.password_refused() {
            return self.signin_use_token(w, cx);
        }
        let Some(git) = &f.git else { return };
        let Some((target, keeper)) = git.remote().cloned() else {
            return;
        };
        if keeper == Keeper::Nobody {
            return;
        }
        let token = f.way != Way::Password;
        let typed = git.password.read(cx).value().to_string();
        git.password.update(cx, |i, cx| i.set_value("", w, cx));
        let secret = if token {
            Secret::trimmed(typed)
        } else {
            Secret::typed(typed)
        };
        let mut user = git.name.read(cx).value().trim().to_string();
        if token && user.is_empty() {
            user = target.token_user().unwrap_or_default().to_string();
        }
        if let Some(g) = self.signin_flow.as_mut() {
            g.busy = true;
            g.error = None;
        }
        cx.notify();
        let (runner, repo) = (
            self.login_runner(),
            self.repo.as_ref().map(|st| st.repo.clone()),
        );
        let cloning = matches!(f.then, Some(After::Clone(_)));
        self.doing(s::SIGNING_IN, &target.host);
        let shown = self.activity_begin(None, cx);
        cx.spawn_in(w, async move |this, cx| {
            let r = match repo.filter(|_| !cloning) {
                Some(repo) => repo.save_login(&target, &user, secret).await,
                None => saved_login::save(&runner, &target, &user, secret).await,
            };
            let _ = this.update_in(cx, |this, w, cx| {
                match r.is_ok() {
                    true => this.activity_over(shown, cx),
                    false => this.activity_dropped(),
                }
                this.signin_git_saved(r.map(|()| target), token, w, cx)
            });
        })
        .detach();
    }

    fn signin_git_saved(
        &mut self,
        r: Result<Target, LoginError>,
        token: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(f) = self.signin_flow.as_mut() else {
            return;
        };
        f.busy = false;
        match r {
            Err(e) => f.error = Some(refusal(&e, token)),
            Ok(target) => {
                let then = f.then.take();
                self.signin_flow = None;
                w.close_dialog(cx);
                self.op_error = None;
                if let Some(then) = then {
                    self.signin_carry_on(then, w, cx);
                }
                self.op_notice = Some(crate::msg!("gl-saved-host", host = target.host));
                if self.repo_page.is_some() {
                    self.read_accounts(cx);
                }
                // Bitbucket's own features read the same saved login.
                self.refresh_github(true, cx);
            }
        }
        cx.notify();
    }

    /// Back to a token, from a host that takes no passwords.
    fn signin_use_token(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.signin_flow.as_mut() else {
            return;
        };
        f.way = Way::Token;
        let to = if f.through_cli() && f.gh_found == Some(true) {
            Screen::Token
        } else {
            Screen::GitLogin
        };
        self.signin_go(to, w, cx);
    }

    /// "Continue without it": git keeps the token, and gh is not needed.
    fn signin_without_gh(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.signin_flow.as_mut() {
            f.way = Way::Token;
        }
        self.signin_go(Screen::GitLogin, w, cx);
    }

    /// The way on without gh, on the screen that says it is missing.
    pub(super) fn render_without_gh(&self, f: &SignInFlow, cx: &mut Context<Self>) -> Option<Div> {
        f.git.as_ref().filter(|g| g.offered())?;
        let go = cx.listener(|this, _, w, cx| this.signin_without_gh(w, cx));
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(s::GL_WITHOUT_GH_NOTE),
                )
                .child(
                    div().flex().child(
                        button::secondary("si-without-gh", Size::Regular)
                            .label(s::GL_WITHOUT_GH)
                            .on_click(go),
                    ),
                ),
        )
    }

    /// The git login screen's body; lines for Details are added to `details`.
    pub(super) fn render_git_login(
        &self,
        f: &SignInFlow,
        details: &mut Vec<String>,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme().clone();
        let mut body = div().flex().flex_col().gap_3().w_full();
        let Some(git) = &f.git else { return body };
        let (target, keeper) = match &git.found {
            None => return body.child(crate::ui::pattern::loading(s::SI_CHECKING, cx)),
            Some(None) => return body.child(s::GL_NOT_HTTPS),
            Some(Some(found)) => found,
        };
        if f.password_refused() {
            return body.child(crate::msg!("gl-tokens-only-host", host = target.host));
        }
        let quiet = |t: &'static str| div().text_sm().text_color(theme.muted_foreground).child(t);
        let kept = match keeper {
            Keeper::Nobody => {
                details.push(crate::msg!(
                    "gl-nobody-detail-helper-command",
                    helper_command = helper_command()
                ));
                return body.child(s::GL_NOBODY);
            }
            Keeper::PlainFile => s::GL_KEPT_FILE,
            Keeper::Memory => s::GL_KEPT_MEMORY,
            Keeper::Helper => s::GL_KEPT_HELPER,
        };
        let token = f.way != Way::Password;
        if token
            && let Some(page) = crate::forge::signin::git_token_page(&target.host, &target.path)
        {
            body = body.child(
                div().flex().child(
                    button::secondary("si-git-page", Size::Regular)
                        .label(s::SI_OPEN_TOKEN_PAGE)
                        .icon(icons::OPEN_LINK)
                        .on_click(move |_, _, cx| cx.open_url(&page)),
                ),
            );
        }
        let field = |label: &'static str, input: Input| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w_1_4().flex_none().text_sm().child(label))
                .child(div().flex_1().min_w_0().child(input))
        };
        let secret = if token { s::SI_TOKEN } else { s::GL_PASSWORD };
        if !(token && target.token_user().is_some()) {
            body = body.child(field(s::GL_NAME.get(), Input::new(&git.name)));
        }
        body.child(field(
            secret.get(),
            Input::new(&git.password).cleanable(true),
        ))
        .when(!token, |d| d.child(quiet(s::GL_TWO_STEP.get())))
        .child(quiet(kept.get()))
    }

    /// The git login screen's main button: Sign in, or the way back to a token; none when there
    /// is nothing to sign in with.
    pub(super) fn git_login_button(
        &self,
        f: &SignInFlow,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let label = if f.password_refused() {
            s::GL_USE_TOKEN
        } else {
            let (_, keeper) = f.git.as_ref()?.remote()?;
            if *keeper == Keeper::Nobody {
                return None;
            }
            if f.busy {
                s::TOK_SIGNING_IN
            } else {
                s::TOK_SIGN_IN
            }
        };
        Some(
            button::primary("si-git-next", Size::Regular)
                .label(label)
                .disabled(f.busy)
                .on_click(cx.listener(|this, _, w, cx| this.signin_git_save(w, cx)))
                .into_any_element(),
        )
    }

    /// "Sign in…" on the repository's Saved login row.
    pub(super) fn open_git_sign_in(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.open_sign_in(None, w, cx);
        if let Some(f) = self.signin_flow.as_mut() {
            f.keep_in_git();
        }
        cx.notify();
    }

    /// "Forget" on the Saved login row, asked first.
    pub(super) fn forget_git_login(
        &mut self,
        user: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm(
            w,
            cx,
            s::GL_FORGET_TITLE.get(),
            s::GL_FORGET_BODY.into(),
            s::GL_FORGET.get(),
            move |this, w, cx| {
                let user = user.clone();
                this.doing(s::FORGETTING_LOGIN, "");
                this.run_write(
                    w,
                    cx,
                    move |r| async move {
                        match r.login_target().await {
                            Some(t) => saved_login::forget(&r.git, &t, &user)
                                .await
                                .map_err(|e| branches::error_text(&e)),
                            None => Err(s::GL_NOT_HTTPS.into()),
                        }
                    },
                    |this, _, cx| {
                        this.op_notice = Some(s::GL_FORGOTTEN.into());
                        this.read_accounts(cx);
                    },
                );
            },
        );
    }
}
