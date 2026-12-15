//! "Sign in with a token" on the Settings page's Accounts section (phase 15b): gh installed, the
//! token page with the suggested permissions, signing in (the token pasted into a masked field
//! and handed straight to gh, or gh's own prompt in a terminal, or gh's browser flow), git in this
//! repository pointed at that account, and a check of who is signed in and where gh keeps the
//! token. Pure parts in `github::token_login` and `github::permissions`. The token is never kept:
//! the field is emptied (which also clears its undo history) the moment Sign in is pressed, and
//! the string is wiped after gh has read it.

use std::path::PathBuf;

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Disableable as _, Sizable as _};

use super::*;
use crate::github::accounts;
use crate::github::permissions::{self, Feature, Refusal};
use crate::github::token_login::{self as tl, Entry, Finding, Method, Store};
use crate::ui::zoom::px;

/// What the guide shows. Cloned with `AccountsInfo` each frame (the input is a handle).
#[derive(Clone, Default)]
pub(crate) struct TokenGuide {
    /// The masked token field (made when the Settings page opens).
    pub input: Option<Entity<InputState>>,
    /// `None`: not read yet; `Some(None)`: gh is missing.
    pub gh_version: Option<Option<String>>,
    pub features: Vec<Feature>,
    /// The gh config folder this sign-in goes to.
    pub folder: Option<PathBuf>,
    pub busy: bool,
    /// The repo-local helper points at `folder`.
    pub helper_set: Option<bool>,
    pub status: Option<Result<Vec<tl::Status>, String>>,
    pub note: Option<Result<String, String>>,
}

/// The checklist label of each feature.
fn feature_label(f: Feature) -> &'static str {
    match f {
        Feature::Browse => s::TOK_FEATURE_BROWSE,
        Feature::Push => s::TOK_FEATURE_PUSH,
        Feature::ViewPulls => s::TOK_FEATURE_VIEW_PRS,
        Feature::WritePulls => s::TOK_FEATURE_WRITE_PRS,
        Feature::ReadIssues => s::TOK_FEATURE_READ_ISSUES,
        Feature::WriteIssues => s::TOK_FEATURE_WRITE_ISSUES,
        Feature::Checks => s::TOK_FEATURE_CHECKS,
        Feature::Updates => s::TOK_FEATURE_UPDATES,
    }
}

/// A refused write in plain words, with the permission it needs and the token page; `None` when
/// `stderr` is not a permission refusal (shown as git's or gh's own text then).
pub(super) fn refusal_text(stderr: &str) -> Option<String> {
    let r = permissions::refusal(stderr)?;
    let what = match r {
        Refusal::Push => s::TOK_REFUSED_PUSH,
        Refusal::PullRequest => s::TOK_REFUSED_PR,
        Refusal::Issue => s::TOK_REFUSED_ISSUE,
        Refusal::Other => "",
    };
    let first = match r.needs() {
        Some((p, a)) => format!(
            "{} {what} {} {}: {}.",
            s::TOK_REFUSED_READ_ONLY,
            s::TOK_REFUSED_NEEDS,
            p.name(),
            a.name()
        ),
        None => s::TOK_REFUSED_OTHER.to_string(),
    };
    Some(format!(
        "{first} {} {}",
        s::TOK_REFUSED_FIX,
        tl::TOKEN_PAGE_URL
    ))
}

/// The palette commands of the guide, on the workspace's root.
pub(super) fn bind_actions(d: Stateful<Div>, cx: &mut Context<Workspace>) -> Stateful<Div> {
    d.on_action(cx.listener(|this, _: &TokenCopyLink, _, cx| this.token_copy_link(cx)))
        .on_action(cx.listener(|_, _: &TokenOpenPage, _, cx| cx.open_url(tl::TOKEN_PAGE_URL)))
        .on_action(cx.listener(|this, _: &TokenPaste, w, cx| this.token_focus_paste(w, cx)))
        .on_action(cx.listener(|this, _: &TokenTerminal, _, cx| {
            this.token_sign_in(Entry::Terminal(Method::Token), cx)
        }))
        .on_action(cx.listener(|this, _: &TokenUseForGit, _, cx| this.token_use_for_git(cx)))
        .on_action(cx.listener(|this, _: &TokenCheck, _, cx| this.token_check(cx)))
}

impl Workspace {
    fn guide(&mut self) -> &mut TokenGuide {
        &mut self.accounts_info.token
    }

    /// The gh folder chosen for this repository, if any, and the login it expects.
    fn token_choice(&self) -> (Option<PathBuf>, Option<String>) {
        let Some(st) = self.repo.as_ref() else {
            return (None, None);
        };
        let c = self.settings.repo(&st.repo.root).gh_account;
        (
            c.as_ref().and_then(|a| a.config_dir.clone()),
            c.map(|a| a.login),
        )
    }

    /// The folder this sign-in goes to: the repository's chosen app folder, else a fresh one.
    fn token_folder(&mut self) -> Option<PathBuf> {
        if let Some(f) = self.accounts_info.token.folder.clone() {
            return Some(f);
        }
        let f = self
            .token_choice()
            .0
            .or_else(|| crate::app::settings::data_dir().map(|d| accounts::next_dir(&d)))?;
        self.guide().folder = Some(f.clone());
        Some(f)
    }

    /// Makes the masked field and reads gh's version and the current state (Settings opened).
    pub(super) fn init_token_guide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(s::TOK_PASTE_HINT)
        });
        cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, w, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.token_paste_sign_in(w, cx);
            }
        })
        .detach();
        self.accounts_info.token = TokenGuide {
            input: Some(input),
            features: permissions::READ_WRITE.to_vec(),
            ..Default::default()
        };
        self.token_folder();
        self.token_check(cx);
    }

    fn token_copy_link(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(tl::TOKEN_PAGE_URL.into()));
        self.guide().note = Some(Ok(s::TOK_LINK_COPIED.into()));
        self.op_notice = Some(s::TOK_LINK_COPIED.into());
        cx.notify();
    }

    fn token_focus_paste(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.accounts_info.token.input.is_none() {
            self.open_settings_page(w, cx);
        }
        if let Some(i) = self.accounts_info.token.input.clone() {
            i.update(cx, |i, cx| i.focus(w, cx));
        }
    }

    /// Sign in with the pasted token: the field is emptied at once, the text handed to gh on
    /// standard input off the UI thread, then git is set up and the check runs.
    fn token_paste_sign_in(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.accounts_info.token.input.clone() else {
            return;
        };
        let token = input.read(cx).value().to_string();
        input.update(cx, |i, cx| i.set_value("", w, cx));
        if token.trim().is_empty() {
            self.guide().note = Some(Err(s::TOK_EMPTY.into()));
            cx.notify();
            return;
        }
        self.token_run(Entry::Paste, Some(token), cx);
    }

    fn token_sign_in(&mut self, entry: Entry, cx: &mut Context<Self>) {
        self.token_run(entry, None, cx);
    }

    fn token_run(&mut self, entry: Entry, token: Option<String>, cx: &mut Context<Self>) {
        let Some(folder) = self.token_folder() else {
            return;
        };
        let (gh, log) = (self.settings.gh(), self.log.clone());
        self.guide().busy = true;
        self.guide().note = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_spawn(async move {
                    match (entry, token) {
                        (Entry::Paste, Some(t)) => tl::paste_login(&gh, &log, &folder, t),
                        (Entry::Terminal(m), _) => {
                            std::fs::create_dir_all(&folder)
                                .map_err(|e| GitError::Other(e.to_string()))?;
                            let mut argv = vec![gh.display().to_string()];
                            argv.extend(tl::login_args(m));
                            accounts::start_in_terminal(&argv, Some(&folder), &log)
                        }
                        (Entry::Paste, None) => Ok(()),
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.guide().busy = false;
                match r {
                    Ok(()) if entry == Entry::Paste => {
                        this.guide().note = Some(Ok(s::TOK_SIGNED_IN.into()));
                        crate::ui::app_state::read_gh_accounts(cx);
                        this.read_accounts_info(cx);
                        if this.repo.is_some() {
                            this.token_use_for_git(cx);
                        } else {
                            this.token_check(cx);
                        }
                    }
                    Ok(()) => this.guide().note = Some(Ok(s::ACCTS_TERMINAL_OPENED.into())),
                    Err(e) => this.guide().note = Some(Err(branches::error_text(&e))),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Step 4: this repository's git asks gh in the account folder for github.com.
    fn token_use_for_git(&mut self, cx: &mut Context<Self>) {
        let (Some(folder), Some(st)) = (self.token_folder(), self.repo.as_ref()) else {
            self.guide().note = Some(Err(s::TOK_GIT_NO_REPO.into()));
            cx.notify();
            return;
        };
        let git = st.repo.git.clone();
        let gh = self.settings.gh();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_spawn(async move { tl::use_account_for_git(&git, &gh, &folder) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.guide().note = Some(match r {
                    Ok(()) => Ok(s::TOK_GIT_DONE.into()),
                    Err(e) => Err(branches::error_text(&e)),
                });
                this.token_check(cx);
            });
        })
        .detach();
    }

    /// Steps 1 and 5: gh's version, the account folder's sign-in, and whether git here uses it.
    fn token_check(&mut self, cx: &mut Context<Self>) {
        let folder = self.token_folder();
        let (gh, log) = (self.settings.gh(), self.log.clone());
        let git = self.repo.as_ref().map(|s| s.repo.git.clone());
        cx.spawn(async move |this, cx| {
            let (ver, status, helper) = cx
                .background_spawn(async move {
                    let ver = tl::gh_version(&gh, &log);
                    let status = match (&ver, &folder) {
                        (Some(_), Some(f)) if f.exists() => Some(
                            tl::check(&gh, &log, Some(f)).map_err(|e| branches::error_text(&e)),
                        ),
                        (Some(_), Some(_)) => Some(Ok(Vec::new())),
                        _ => None,
                    };
                    let helper = match (&git, &folder) {
                        (Some(g), Some(f)) => {
                            Some(tl::helper_is_set(&tl::local_helpers(g), &gh, f))
                        }
                        _ => None,
                    };
                    (ver, status, helper)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let g = this.guide();
                g.gh_version = Some(ver);
                g.status = status;
                g.helper_set = helper;
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_feature(&mut self, f: Feature, on: bool, cx: &mut Context<Self>) {
        let list = &mut self.guide().features;
        list.retain(|x| *x != f);
        if on {
            list.push(f);
        }
        cx.notify();
    }

    pub(super) fn render_token_guide(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let g = self.accounts_info.token.clone();
        let (_, expected) = self.token_choice();
        let mono = theme.mono_font_family.clone();
        let muted = |t: String| div().text_xs().text_color(theme.muted_foreground).child(t);
        let step = |t: &'static str| div().pt_2().font_weight(FontWeight::SEMIBOLD).child(t);
        let code =
            |id: SharedString, t: String| div().id(id).font_family(mono.clone()).text_xs().child(t);
        let button = |b: Button, label: &'static str, enabled: bool| {
            b.small()
                .label(label)
                .disabled(!enabled)
                .map(crate::ui::size::small)
        };
        let ready = !g.busy;

        let mut col = div()
            .id("token-guide")
            .flex()
            .flex_col()
            .gap_1()
            .mt_2()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(Icon::new(IconName::KeyRound).small())
                    .child(s::TOK_HEADING),
            )
            .child(muted(s::TOK_INTRO.into()));

        // 1. gh.
        col = col.child(step(s::TOK_STEP_GH));
        match &g.gh_version {
            None => col = col.child(muted(s::TOK_GH_CHECKING.into())),
            Some(Some(v)) => {
                col = col.child(div().text_sm().child(format!("{} {v}", s::TOK_GH_FOUND)))
            }
            Some(None) => {
                col = col.child(
                    div()
                        .text_sm()
                        .text_color(theme.warning)
                        .child(s::TOK_GH_MISSING),
                );
                let os = tl::Os::current(std::env::consts::OS);
                for (i, (name, cmd)) in tl::install_commands(os).into_iter().enumerate() {
                    col = col.child(code(
                        SharedString::from(format!("tok-install-{i}")),
                        format!("{name}: {cmd}"),
                    ));
                }
            }
        }

        // 2. The token page and permissions.
        col = col
            .child(step(s::TOK_STEP_TOKEN))
            .child(code("tok-url".into(), tl::TOKEN_PAGE_URL.into()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(crate::ui::toolbar::pointer(
                        button(Button::new("tok-copy-link"), s::TOK_COPY_LINK, true)
                            .icon(IconName::Copy)
                            .on_click(cx.listener(|this, _, _, cx| this.token_copy_link(cx))),
                        true,
                    ))
                    .child(crate::ui::toolbar::pointer(
                        button(Button::new("tok-open-page"), s::TOK_OPEN_PAGE, true)
                            .icon(IconName::ExternalLink)
                            .primary()
                            .on_click(|_, _, cx| cx.open_url(tl::TOKEN_PAGE_URL)),
                        true,
                    )),
            );
        for (i, line) in s::TOK_GUIDE.iter().enumerate() {
            col = col.child(
                div()
                    .id(("tok-guide", i))
                    .text_sm()
                    .child(format!("• {line}")),
            );
        }
        col = col.child(div().pt_1().text_sm().child(s::TOK_WANT)).child(
            div()
                .flex()
                .gap_2()
                .child(crate::ui::toolbar::pointer(
                    button(Button::new("tok-preset-read"), s::TOK_PRESET_READ, true).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.guide().features = permissions::READ_ONLY.to_vec();
                            cx.notify();
                        }),
                    ),
                    true,
                ))
                .child(crate::ui::toolbar::pointer(
                    button(Button::new("tok-preset-rw"), s::TOK_PRESET_RW, true).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.guide().features = permissions::READ_WRITE.to_vec();
                            cx.notify();
                        }),
                    ),
                    true,
                )),
        );
        let mut checks = div().flex().flex_col().gap_1();
        for (i, f) in permissions::FEATURES.into_iter().enumerate() {
            let on = g.features.contains(&f);
            checks = checks.child(
                Checkbox::new(("tok-feature", i))
                    .label(feature_label(f))
                    .checked(on)
                    .on_click(
                        cx.listener(move |this, c: &bool, _, cx| this.toggle_feature(f, *c, cx)),
                    ),
            );
        }
        let perms = permissions::as_text(&permissions::minimum(&g.features));
        let perms_copy = perms.clone();
        col = col
            .child(checks)
            .child(div().pt_1().text_sm().child(s::TOK_PERMS))
            .children(
                perms
                    .lines()
                    .enumerate()
                    .map(|(i, l)| code(SharedString::from(format!("tok-perm-{i}")), l.into())),
            )
            .child(
                div().flex().child(crate::ui::toolbar::pointer(
                    button(Button::new("tok-copy-perms"), s::TOK_COPY_PERMS, true)
                        .icon(IconName::Copy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(perms_copy.clone()));
                            this.guide().note = Some(Ok(s::TOK_PERMS_COPIED.into()));
                            cx.notify();
                        })),
                    true,
                )),
            )
            .when(g.features.contains(&Feature::Checks), |d| {
                d.child(muted(s::TOK_CHECKS_NOTE.into()))
            });

        // 3. Sign in.
        col = col.child(step(s::TOK_STEP_SIGNIN));
        if let Some(f) = &g.folder {
            col = col.child(clip(
                "tok-folder",
                format!("{} {}", s::TOK_FOLDER, f.display()),
            ));
        }
        if let Some(input) = &g.input {
            col = col.child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(Input::new(input).small()))
                    .child(crate::ui::toolbar::pointer(
                        button(
                            Button::new("tok-sign-in"),
                            if g.busy {
                                s::TOK_SIGNING_IN
                            } else {
                                s::TOK_SIGN_IN
                            },
                            ready,
                        )
                        .primary()
                        .on_click(cx.listener(|this, _, w, cx| this.token_paste_sign_in(w, cx))),
                        ready,
                    )),
            );
        }
        col = col.child(muted(s::TOK_OR.into())).child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(crate::ui::toolbar::pointer(
                    button(Button::new("tok-terminal"), s::TOK_TERMINAL, ready)
                        .icon(IconName::SquareTerminal)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.token_sign_in(Entry::Terminal(Method::Token), cx)
                        })),
                    ready,
                ))
                .child(crate::ui::toolbar::pointer(
                    button(Button::new("tok-browser"), s::TOK_BROWSER, ready)
                        .icon(IconName::Globe)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.token_sign_in(Entry::Terminal(Method::Browser), cx)
                        })),
                    ready,
                )),
        );
        col = col.child(muted(s::TOK_ANSWERS.into()));
        for (i, (q, a)) in tl::expected_answers(Method::Token).into_iter().enumerate() {
            col = col.child(
                div()
                    .id(("tok-answer", i))
                    .flex()
                    .gap_2()
                    .text_xs()
                    .child(clip(("tok-q", i), q.to_string()).flex_1())
                    .child(
                        div()
                            .w(px(200.))
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(a),
                    ),
            );
        }

        // 4. git for this repository.
        col = col.child(step(s::TOK_STEP_GIT));
        if self.repo.is_none() {
            col = col.child(muted(s::TOK_GIT_NO_REPO.into()));
        } else {
            col = col
                .child(div().text_sm().child(match g.helper_set {
                    Some(true) => s::TOK_GIT_IS_SET,
                    _ => s::TOK_GIT_NOT_SET,
                }))
                .child(
                    div().flex().child(crate::ui::toolbar::pointer(
                        button(Button::new("tok-git"), s::TOK_GIT_SET, ready)
                            .on_click(cx.listener(|this, _, _, cx| this.token_use_for_git(cx))),
                        ready,
                    )),
                );
        }

        // 5. Check.
        col = col.child(step(s::TOK_STEP_CHECK));
        match &g.status {
            None => {}
            Some(Err(e)) => {
                col = col.child(div().text_sm().text_color(theme.danger).child(e.clone()))
            }
            Some(Ok(list)) => {
                if let Some(a) = list.first() {
                    let store = match &a.store {
                        Store::Keyring => s::TOK_STORE_KEYRING.to_string(),
                        Store::PlainText(p) | Store::Environment(p) => p.clone(),
                    };
                    col = col
                        .child(div().text_sm().child(format!("{} {}", s::TOK_HOST, a.host)))
                        .child(
                            div()
                                .text_sm()
                                .child(format!("{} @{}", s::TOK_USER, a.login)),
                        )
                        .child(clip("tok-store", format!("{} {store}", s::TOK_STORE)));
                }
                let found = tl::findings(list, expected.as_deref());
                if found.is_empty() {
                    col = col.child(
                        div()
                            .text_sm()
                            .text_color(theme.green)
                            .child(s::TOK_ALL_GOOD),
                    );
                }
                for (i, f) in found.into_iter().enumerate() {
                    let t = match f {
                        Finding::NotSignedIn => s::TOK_WARN_NONE.to_string(),
                        Finding::Error(e) => format!("{} {e}", s::TOK_WARN_ERROR),
                        Finding::UnexpectedAccount { expected, found } => {
                            format!("{} @{expected} (@{found})", s::TOK_WARN_ACCOUNT)
                        }
                        Finding::PlainText(p) => format!("{} {p}", s::TOK_WARN_PLAIN),
                        Finding::FromEnvironment(n) => format!("{} {n}", s::TOK_WARN_ENV),
                    };
                    col = col.child(
                        div()
                            .id(("tok-warn", i))
                            .flex()
                            .gap_1()
                            .text_sm()
                            .text_color(theme.warning)
                            .child(Icon::new(IconName::TriangleAlert).small())
                            .child(t),
                    );
                }
            }
        }
        col = col.child(
            div().flex().child(crate::ui::toolbar::pointer(
                button(Button::new("tok-check"), s::TOK_CHECK, ready)
                    .icon(IconName::RefreshCw)
                    .on_click(cx.listener(|this, _, _, cx| this.token_check(cx))),
                ready,
            )),
        );
        match &g.note {
            Some(Ok(t)) => {
                col = col.child(div().text_sm().text_color(theme.green).child(t.clone()))
            }
            Some(Err(e)) => {
                col = col.child(div().text_sm().text_color(theme.danger).child(e.clone()))
            }
            None => {}
        }
        col.child(div().pt_2().text_sm().child(s::TOK_AI_NOTE))
            .into_any_element()
    }
}
