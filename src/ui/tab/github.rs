//! GitHub through the user's own `gh`: the PULL REQUESTS and ISSUES sections of the left panel,
//! pull request badges in the graph, the pull request view in the centre, "Start a pull request",
//! the current branch's checks in the toolbar, and the actions (check out, merge, ready / draft,
//! comment, review, re-run). Reads run in the background on their own timer, only while the
//! window is focused, and back off when GitHub's rate limit is reached; actions go through
//! `run_write` / `run_long` like every other write. Nothing here reads or stores a credential.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::{Disableable as _, Selectable as _};

use super::*;
use crate::app::github_state::{self, Age, PrFilter};
use crate::app::notify;
use crate::forge::github;
use crate::forge::github::text::{self, Line};
use crate::forge::{
    self as forge_api, Availability, ChangeRequest as PullRequest, CheckRun as Run, CheckState,
    Forge, MergeMethod, NewChangeRequest as NewPr, Problem, ReviewKind,
};
use crate::forge::{ChangeRequestDetail as PrDetail, Check};
use crate::git::GitError;
use crate::ui::labels::clip_with_tip;
use crate::ui::zoom::px;

/// How often the timer looks whether a read is due (the interval itself is
/// `github_state::INTERVAL`).
const TICK: Duration = Duration::from_secs(15);

/// The pull request shown in the centre, per window.
pub(super) struct PrView {
    pub number: u64,
    pub detail: Option<PrDetail>,
    pub checks: Vec<Check>,
    pub error: Option<String>,
    /// The files it changes, read from git once its commits are on this computer; `None` while
    /// they are not (or not known yet).
    pub files: Option<Vec<ChangedFile>>,
    /// Its head commit is not on this computer: offer to fetch it.
    pub needs_fetch: bool,
    /// Comments on lines of its diff (N3a).
    pub comments: Vec<forge_api::ReviewComment>,
}

/// What one background read found.
struct GhRead {
    availability: Availability,
    lists: Option<Result<Lists, GitError>>,
}

struct Lists {
    /// Change requests of yours that were merged since the last read (N3b).
    merged: Vec<notify::Notice>,
    prs: Vec<PullRequest>,
    issues: Vec<forge_api::Issue>,
    default_branch: Option<String>,
    runs: Vec<Run>,
}

/// The glyph, colour and words for a check state; a glyph as well as a colour, so the meaning
/// never rests on colour alone.
pub(super) fn check_look(
    c: CheckState,
    theme: &gpui_kit::component::Theme,
) -> (&'static str, Hsla, &'static str) {
    let (colour, words) = match c {
        CheckState::Pass => (theme.success, s::CHECKS_PASS),
        CheckState::Fail => (theme.danger, s::CHECKS_FAIL),
        CheckState::Pending => (theme.warning, s::CHECKS_PENDING),
        CheckState::Neutral => (theme.muted_foreground, s::CHECKS_NEUTRAL),
        CheckState::None => (theme.muted_foreground, s::CHECKS_NONE),
    };
    (check_glyph(c), colour, words)
}

fn check_glyph(c: CheckState) -> &'static str {
    match c {
        CheckState::Pass => "✓",
        CheckState::Fail => "✗",
        CheckState::Pending => "●",
        CheckState::Neutral => "–",
        CheckState::None => "",
    }
}

fn review_words(decision: &str) -> Option<&'static str> {
    match decision {
        "APPROVED" => Some(s::REVIEW_APPROVED),
        "CHANGES_REQUESTED" => Some(s::REVIEW_CHANGES),
        "REVIEW_REQUIRED" => Some(s::REVIEW_REQUIRED),
        _ => None,
    }
}

fn age_text(age: Age) -> String {
    match age {
        Age::JustNow => s::UPDATED_JUST_NOW.to_string(),
        Age::Minutes(m) => s::UPDATED_MIN_AGO.replace("{}", &m.to_string()),
        Age::Hours(h) => s::UPDATED_H_AGO.replace("{}", &h.to_string()),
    }
}

fn problem_text(p: Problem) -> String {
    match p {
        Problem::Missing => s::GH_MISSING.into(),
        Problem::SignedOut => s::GH_SIGNED_OUT.into(),
        Problem::RateLimited => s::GH_RATE_LIMITED.into(),
        Problem::Other(t) => t,
    }
}

fn gh_error(kind: forge_api::ForgeKind, e: GitError) -> String {
    problem_text(forge_api::problem(kind, &e))
}

impl Tab {
    /// Shows `f`'s pull requests and remembers the choice for this repository (D8).
    pub(super) fn set_pr_filter(&mut self, f: PrFilter, cx: &mut Context<Self>) {
        self.pr_filter = f;
        if let Some(root) = self.repo.as_ref().map(|s| s.repo.root.clone()) {
            crate::ui::app_state::update_settings(cx, |st| {
                st.update_repo(&root, |p| p.pr_filter = f)
            });
        }
        cx.notify();
    }

    /// The forge origin is on, for any open repo: plain git (`NoForge`) when it has no provider.
    pub(super) fn forge_target(&self, cx: &App) -> Option<forge_api::Target> {
        let st = self.repo.as_ref()?;
        let kind = st.forge.kind;
        Some(forge_api::Target {
            kind,
            program: self.settings.forge_program(kind),
            dir: st.repo.root.clone(),
            log: self.log.clone(),
            repo: st.forge.repo.clone(),
            host: st.forge.host.clone(),
            config_dir: match kind {
                forge_api::ForgeKind::GitHub => self.gh_config_dir(cx),
                // The account chosen for this repository, when it was made for this provider.
                kind @ (forge_api::ForgeKind::GitLab
                | forge_api::ForgeKind::AzureDevOps
                | forge_api::ForgeKind::Gitea) => {
                    let data = crate::app::settings::data_dir();
                    forge_api::accounts::chosen_dir(
                        kind,
                        &self.settings.repo(&st.repo.root),
                        data.as_deref(),
                    )
                }
                forge_api::ForgeKind::Bitbucket | forge_api::ForgeKind::Plain => None,
            },
        })
    }

    /// What the open repo's forge can do (nothing for plain git or no repo).
    pub(super) fn forge_capabilities(&self) -> forge_api::Capabilities {
        self.repo
            .as_ref()
            .map_or(forge_api::Capabilities::NONE, |s| {
                s.forge.kind.capabilities()
            })
    }

    /// The forge backend for the open repo, when origin has a provider with change requests.
    pub(super) fn gh(&self, cx: &App) -> Option<Arc<dyn Forge>> {
        if !self.forge_capabilities().change_requests {
            return None;
        }
        Some(self.forge_target(cx)?.open())
    }

    /// The gh config folder for the account this repository uses (D15): the one the account
    /// switcher shows, so with only an app-added account and nothing chosen, that account is used
    /// rather than the signed-out own config. `None` is the user's own gh config.
    pub(super) fn gh_config_dir(&self, cx: &App) -> Option<std::path::PathBuf> {
        match self.shown_gh_account(cx) {
            Some(a) => a.config_dir,
            None => {
                let root = &self.repo.as_ref()?.repo.root;
                github::accounts::config_dir_for(&self.settings.repo(root))
            }
        }
    }

    /// Starts the timer that reads GitHub again every `github_state::INTERVAL`, only while this
    /// window is the active one (a window in the background never spends the rate limit).
    pub(super) fn start_github_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._gh_task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut was_active = false;
            loop {
                cx.background_executor().timer(TICK).await;
                let alive = this.update_in(cx, |this, window, cx| {
                    let active = window.is_window_active();
                    let now = Instant::now();
                    let g = this.repo.as_ref().map(|s| &s.github);
                    // N3b (D3): on gaining focus, and every five minutes while the app is open.
                    let focus =
                        active && !was_active && g.is_some_and(|g| g.may_read_on_focus(now));
                    let poll = !active && g.is_some_and(|g| g.may_poll(now));
                    was_active = active;
                    if focus || poll {
                        this.refresh_github(true, cx);
                    } else if active {
                        this.refresh_github(false, cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    /// Reads availability, pull requests, issues and the current branch's checks in the
    /// background. `forced` skips the interval (after a fetch, or the user's refresh), never the
    /// rate-limit pause.
    pub(super) fn refresh_github(&mut self, forced: bool, cx: &mut Context<Self>) {
        let target = self.forge_target(cx);
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        let Some(target) = target.filter(|t| t.kind.capabilities().any()) else {
            // Plain git: nothing to read, and the provider sections stay hidden.
            state.github.availability = Some(Availability::NoProvider);
            return;
        };
        let now = Instant::now();
        if !state.github.may_read(now, forced) {
            return;
        }
        state.github.loading = true;
        let root = state.repo.root.clone();
        let head = state
            .status
            .as_ref()
            .and_then(|s| Some((s.branch.head.clone()?, s.branch.oid.clone()?)));
        let need_default = state.github.default_branch.is_none();
        // N3b: the own change requests open at the last read, to tell a merge when one leaves.
        let login = state.github.login().unwrap_or("").to_string();
        let mine_open: Vec<PullRequest> = state
            .github
            .prs
            .iter()
            .filter(|p| !login.is_empty() && p.author.login.eq_ignore_ascii_case(&login))
            .cloned()
            .collect();
        cx.spawn(async move |this, cx| {
            // Awaited on the foreground: a slow or offline provider holds no thread.
            let read = async move {
                let availability = target.availability().await;
                if !matches!(availability, Availability::Ready { .. }) {
                    return GhRead {
                        availability,
                        lists: None,
                    };
                }
                let gh = target.open();
                let lists = async {
                    let prs = gh.change_requests().await?;
                    let issues = gh.issues().await?;
                    let default_branch = if need_default {
                        gh.default_branch().await.ok()
                    } else {
                        None
                    };
                    let runs = match &head {
                        Some((branch, oid)) => gh.runs(branch, oid).await?,
                        None => Vec::new(),
                    };
                    // Only a change request of yours that left the open list costs a read.
                    let mut merged = Vec::new();
                    for o in mine_open
                        .iter()
                        .filter(|o| !prs.iter().any(|p| p.number == o.number))
                    {
                        if let Ok(d) = gh.change_request(o.number).await
                            && let Some(m) = notify::merged(o, &d.state)
                        {
                            merged.push(m);
                        }
                    }
                    Ok(Lists {
                        prs,
                        issues,
                        default_branch,
                        runs,
                        merged,
                    })
                }
                .await;
                GhRead {
                    availability,
                    lists: Some(lists),
                }
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.repo.as_mut() else {
                    return;
                };
                if state.repo.root != root {
                    return; // Another repo was opened meanwhile.
                }
                let mut fresh = Vec::new();
                let g = &mut state.github;
                g.loading = false;
                g.availability = Some(read.availability);
                match read.lists {
                    None => {}
                    Some(Ok(l)) => {
                        let login = g.login().unwrap_or("").to_string();
                        let before = g.updated.is_some().then_some(g.prs.as_slice());
                        let (mut new, _) = notify::changes(before, &l.prs, &login);
                        new.extend(l.merged);
                        fresh = new.clone();
                        notify::add(&mut g.notices, new);
                        g.prs = l.prs;
                        g.issues = l.issues;
                        g.head_runs = l.runs;
                        if l.default_branch.is_some() {
                            g.default_branch = l.default_branch;
                        }
                        g.read_ok(Instant::now());
                    }
                    Some(Err(e)) => match forge_api::problem(state.forge.kind, &e) {
                        Problem::RateLimited => {
                            g.rate_limited(Instant::now());
                            g.error = Some(s::GH_RATE_LIMITED.into());
                        }
                        Problem::SignedOut => g.availability = Some(Availability::SignedOut),
                        Problem::Missing => g.availability = Some(Availability::Missing),
                        Problem::Other(t) => g.error = Some(t),
                    },
                }
                this.request_login_pictures(cx);
                this.announce(fresh, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Fetches the GitHub pictures of pull request authors (the same module, cache and
    /// `no_avatars` switch as remote pictures).
    fn request_login_pictures(&mut self, cx: &mut Context<Self>) {
        if self.settings.no_avatars {
            return;
        }
        let Some(dir) = avatar::cache_dir() else {
            return;
        };
        let mut logins: Vec<String> = Vec::new();
        if let Some(st) = self.repo.as_ref() {
            logins.extend(st.github.prs.iter().map(|p| p.author.login.clone()));
        }
        if let Some(d) = self.pr_view.as_ref().and_then(|v| v.detail.as_ref()) {
            logins.push(d.author.login.clone());
        }
        for login in logins {
            // Bots (`app/name`) have no picture at github.com/<login>.png.
            if login.is_empty() || login.contains('/') {
                continue;
            }
            let key = avatar::owner_key(&login);
            if !self.avatars.begin(&key) {
                continue;
            }
            let (avatars, dir) = (self.avatars.clone(), dir.clone());
            cx.spawn(async move |this, cx| {
                let result = {
                    let login = login.clone();
                    async move { avatar::resolve_owner(&login, &dir).await }.await
                };
                avatars.finish(&key, result);
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
    }

    fn login_face(
        &self,
        login: &str,
        size: Pixels,
        theme: &gpui_kit::component::Theme,
    ) -> AnyElement {
        avatar_face(
            self.avatars.get(&avatar::owner_key(login)),
            login.rsplit('/').next().unwrap_or(login),
            size,
            theme,
        )
    }

    /// "Check again" after installing gh or signing in.
    fn recheck_github(&mut self, cx: &mut Context<Self>) {
        if let Some(st) = self.repo.as_mut() {
            st.github.availability = None;
        }
        self.refresh_github(true, cx);
    }

    // The pull request view

    pub(super) fn open_pr(&mut self, number: u64, cx: &mut Context<Self>) {
        let Some(gh) = self.gh(cx) else {
            return;
        };
        self.close_diff(cx);
        self.pr_view = Some(PrView {
            number,
            detail: None,
            checks: Vec::new(),
            error: None,
            files: None,
            needs_fetch: false,
            comments: Vec::new(),
        });
        self.load_pr(gh, number, cx);
        cx.notify();
    }

    fn load_pr(&mut self, gh: Arc<dyn Forge>, number: u64, cx: &mut Context<Self>) {
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        let kind = gh.kind();
        cx.spawn(async move |this, cx| {
            let result = async move {
                let detail = gh.change_request(number).await?;
                let checks = gh.checks(number).await.unwrap_or_default();
                let comments = if gh.capabilities().inline_comments {
                    gh.review_comments(number).await.unwrap_or_default()
                } else {
                    Vec::new()
                };
                Ok::<_, GitError>((detail, checks, comments))
            }
            .await;
            let result = match result {
                Ok((detail, checks, comments)) => {
                    let local = repo.has_commit(&detail.head_sha).await
                        && repo.has_commit(&detail.base_sha).await;
                    let files = if local {
                        repo.range_files(&detail.base_sha, &detail.head_sha)
                            .await
                            .ok()
                    } else {
                        None
                    };
                    Ok((detail, checks, files, comments))
                }
                Err(e) => Err(e),
            };
            let _ = this.update(cx, |this, cx| {
                let Some(view) = this.pr_view.as_mut().filter(|v| v.number == number) else {
                    return;
                };
                match result {
                    Ok((detail, checks, files, comments)) => {
                        view.comments = comments;
                        view.needs_fetch = files.is_none();
                        view.files = files;
                        view.detail = Some(detail);
                        view.checks = checks;
                        view.error = None;
                    }
                    Err(e) => view.error = Some(gh_error(kind, e)),
                }
                this.request_login_pictures(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn reload_pr(&mut self, cx: &mut Context<Self>) {
        if let (Some(gh), Some(n)) = (self.gh(cx), self.pr_view.as_ref().map(|v| v.number)) {
            self.load_pr(gh, n, cx);
        }
        self.refresh_github(true, cx);
    }

    pub(super) fn close_pr(&mut self, cx: &mut Context<Self>) {
        if self.pr_view.take().is_some() {
            cx.notify();
        }
    }

    /// Runs a `gh` action as a write; afterwards the lists and the open pull request are read
    /// again, and `done` is said in the notice line.
    pub(super) fn gh_action<F>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        done: String,
        f: impl FnOnce(Arc<dyn Forge>) -> F + Send + 'static,
    ) where
        F: std::future::Future<Output = Result<(), GitError>> + Send + 'static,
    {
        let Some(gh) = self.gh(cx) else {
            return;
        };
        self.run_write(
            window,
            cx,
            move |_| async move {
                let kind = gh.kind();
                f(gh).await.map_err(|e| gh_error(kind, e))
            },
            move |this, _, cx| {
                this.op_notice = Some(done);
                this.reload_pr(cx);
            },
        );
    }

    pub(super) fn checkout_pr(&mut self, number: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.gh_action(window, cx, s::GH_DONE.into(), move |gh| async move {
            gh.checkout(number).await
        });
    }

    fn set_pr_draft(
        &mut self,
        number: u64,
        draft: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.gh_action(window, cx, s::GH_DONE.into(), move |gh| async move {
            gh.set_draft(number, draft).await
        });
    }

    /// Fetches the pull request's head so its files can be diffed here.
    fn fetch_pr_commits(&mut self, number: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(remote) = self.repo.as_ref().and_then(|s| s.default_remote()) else {
            return;
        };
        self.run_long_then(
            s::FETCHING_PR,
            window,
            cx,
            move |r, p| async move {
                let (r, p) = (&r, &p);
                r.fetch_pr_head(&remote, number, p).await
            },
            |this, _, cx| this.reload_pr(cx),
        );
    }

    fn merge_pr_dialog(&mut self, number: u64, window: &mut Window, cx: &mut Context<Self>) {
        let method = Rc::new(Cell::new(MergeMethod::Merge));
        let delete = Rc::new(Cell::new(true));
        let weak = cx.entity().downgrade();
        let title = self
            .pr_view
            .as_ref()
            .and_then(|v| v.detail.as_ref())
            .map(|d| format!("#{} {}", d.number, d.title))
            .unwrap_or_else(|| format!("#{number}"));
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (m, d, weak) = (method.clone(), delete.clone(), weak.clone());
            let choice = |id: &'static str, label: &'static str, which: MergeMethod| {
                let m = m.clone();
                crate::ui::button::secondary(id, crate::ui::button::Size::Small)
                    .label(label)
                    .selected(m.get() == which)
                    .on_click(move |_, window, _| {
                        m.set(which);
                        window.refresh();
                    })
            };
            let d2 = d.clone();
            alert
                .title(s::MERGE_PR_TITLE)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .w_full()
                        .child(clip("merge-pr-name", title.clone()))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_1()
                                .child(choice("m-merge", s::MERGE_METHOD_MERGE, MergeMethod::Merge))
                                .child(choice(
                                    "m-squash",
                                    s::MERGE_METHOD_SQUASH,
                                    MergeMethod::Squash,
                                ))
                                .child(choice(
                                    "m-rebase",
                                    s::MERGE_METHOD_REBASE,
                                    MergeMethod::Rebase,
                                )),
                        )
                        .child(
                            Checkbox::new("m-delete")
                                .label(s::MERGE_DELETE_BRANCH)
                                .checked(d.get())
                                .on_click(move |c: &bool, window, _| {
                                    d2.set(*c);
                                    window.refresh();
                                }),
                        ),
                )
                .confirm()
                .ok_text(s::MERGE_PR_OK)
                .ok_variant(ButtonVariant::Danger)
                .cancel_text(s::CANCEL)
                .on_ok(move |_, window, cx| {
                    let (method, delete) = (m.get(), d.get());
                    let _ = weak.update(cx, |this, cx| {
                        this.gh_action(window, cx, s::GH_DONE.into(), move |gh| async move {
                            gh.merge(number, method, delete).await
                        });
                    });
                    true
                })
        });
    }

    /// A dialog with one multi-line text box; `required` refuses an empty text.
    fn text_dialog(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        words: (&'static str, &'static str, &'static str),
        required: Option<&'static str>,
        on_ok: impl Fn(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.text_dialog_filled(window, cx, words, required, None, on_ok);
    }

    /// [`Self::text_dialog`] with its text filled in (a suggested change starts from the lines).
    pub(super) fn text_dialog_filled(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        words: (&'static str, &'static str, &'static str),
        required: Option<&'static str>,
        initial: Option<String>,
        on_ok: impl Fn(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let (title, placeholder, ok) = words;
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(4, 12)
                .placeholder(placeholder)
        });
        if let Some(t) = initial {
            input.update(cx, |i, cx| i.set_value(t, window, cx));
        }
        let weak = cx.entity().downgrade();
        let on_ok = Rc::new(on_ok);
        let field = input.clone();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (weak, on_ok, input) = (weak.clone(), on_ok.clone(), input.clone());
            alert
                .title(title)
                .child(div().w_full().child(Textarea::new(&input)))
                .confirm()
                .ok_text(ok)
                .ok_variant(ButtonVariant::Primary)
                .cancel_text(s::CANCEL)
                .on_ok(move |_, window, cx| {
                    let text = input.read(cx).value().trim().to_string();
                    if text.is_empty()
                        && let Some(why) = required
                    {
                        let _ = weak.update(cx, |this, cx| {
                            this.op_error = Some(why.into());
                            cx.notify();
                        });
                        return true;
                    }
                    let _ = weak.update(cx, |this, cx| on_ok(this, text, window, cx));
                    true
                })
        });
        field.update(cx, |i, cx| i.focus(window, cx));
    }

    fn comment_pr(&mut self, number: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.text_dialog(
            window,
            cx,
            (s::COMMENT_TITLE, s::COMMENT_PLACEHOLDER, s::SEND),
            Some(s::COMMENT_PLACEHOLDER),
            move |this, body, w, cx| {
                this.gh_action(w, cx, s::GH_DONE.into(), move |gh| async move {
                    gh.comment(number, &body).await
                })
            },
        );
    }

    fn review_pr(
        &mut self,
        number: u64,
        kind: ReviewKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (words, required) = match kind {
            ReviewKind::Approve => ((s::APPROVE_TITLE, s::APPROVE_PLACEHOLDER, s::SEND), None),
            ReviewKind::RequestChanges => (
                (s::REQUEST_CHANGES_TITLE, s::COMMENT_PLACEHOLDER, s::SEND),
                Some(s::CHANGES_NEED_TEXT),
            ),
        };
        self.text_dialog(window, cx, words, required, move |this, body, w, cx| {
            this.gh_action(w, cx, s::GH_DONE.into(), move |gh| async move {
                gh.review(number, kind, &body).await
            })
        });
    }

    fn rerun_failed(&mut self, run: Run, window: &mut Window, cx: &mut Context<Self>) {
        let done = format!("{} {}", s::RERUN_STARTED, run.pipeline);
        self.gh_action(window, cx, done, move |gh| async move {
            gh.rerun_failed(run.id).await
        });
    }

    // Start a pull request

    /// From a branch's menu: reads the commits it would contain, then opens the dialog with the
    /// title and description filled in from them.
    pub(super) fn start_pull_request(
        &mut self,
        branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if !state.forge.kind.capabilities().change_requests {
            self.op_error = Some(s::GH_NOT_GITHUB.into());
            cx.notify();
            return;
        }
        if self.needs_sign_in(cx) {
            self.open_sign_in(
                Some(super::signin_dialog::After::PullRequest { branch }),
                window,
                cx,
            );
            return;
        }
        // A remote branch (`origin/feat`) starts a pull request for `feat`.
        let branch = match crate::git::refs::split_remote(&branch, &state.remotes) {
            Some((_, b)) if !state.refs_of(RefKind::Branch).any(|r| r.name == branch) => {
                b.to_string()
            }
            _ => branch,
        };
        // The base in settings wins; then the repository's default branch.
        let base = self
            .settings
            .default_pr_base
            .clone()
            .or_else(|| state.github.default_branch.clone())
            .unwrap_or_else(|| "main".into());
        let remote = state.default_remote();
        let local = state
            .refs_of(RefKind::Branch)
            .find(|r| r.name == branch)
            .cloned();
        let needs_push = local
            .as_ref()
            .is_some_and(|r| r.upstream.is_none() || r.ahead > 0 || r.gone);
        let repo = state.repo.clone();
        let (b, from) = (
            branch.clone(),
            match &remote {
                Some(r) => format!("{r}/{base}"),
                None => base.clone(),
            },
        );
        cx.spawn_in(window, async move |this, cx| {
            let msgs = async move {
                match repo.messages_between(&from, &b).await {
                    Ok(m) => Ok(m),
                    Err(_) => repo.messages_between(&base_only(&from), &b).await,
                }
            }
            .await
            .unwrap_or_default();
            let _ = this.update_in(cx, |this, window, cx| {
                let subjects: Vec<String> = msgs.iter().map(|m| m.subject.clone()).collect();
                let single = msgs.first().map(|m| m.body.clone()).unwrap_or_default();
                let (title, body) = text::prefill(&branch, &subjects, &single);
                let base = this
                    .settings
                    .default_pr_base
                    .clone()
                    .or_else(|| {
                        this.repo
                            .as_ref()
                            .and_then(|s| s.github.default_branch.clone())
                    })
                    .unwrap_or_else(|| "main".into());
                this.pr_dialog(branch, base, title, body, needs_push, remote, window, cx);
            });
        })
        .detach();
    }

    #[allow(clippy::too_many_arguments)]
    fn pr_dialog(
        &mut self,
        branch: String,
        base: String,
        title: String,
        body: String,
        needs_push: bool,
        remote: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let line = |cx: &mut Context<Self>, window: &mut Window, ph: &'static str, v: String| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(v))
        };
        let title_in = line(cx, window, s::PR_TITLE, title);
        let base_in = line(cx, window, s::PR_BASE, base);
        let reviewers_in = line(cx, window, s::PR_REVIEWERS, String::new());
        let labels_in = line(cx, window, s::PR_LABELS, String::new());
        let issues_in = line(cx, window, s::PR_ISSUES, String::new());
        let body_in = cx.new(|cx| {
            let mut t = TextareaState::new(window, cx)
                .auto_grow(5, 14)
                .placeholder(s::PR_BODY);
            t.set_value(body, window, cx);
            t
        });
        let draft = Rc::new(Cell::new(false));
        let weak = cx.entity().downgrade();
        let first = title_in.clone();
        let head_label = Rc::new(RefCell::new(branch.clone()));
        // "Write with AI" (D8: only when AI is available here): fills the title and body.
        let assist = self.ai_available(cx).then(|| {
            let (t, b, ba) = (title_in.clone(), body_in.clone(), base_in.clone());
            let (head, remote) = (branch.clone(), remote.clone());
            super::ai_assist::Assist::new(move |ws, me, window, cx| {
                let base = ba.read(cx).value().trim().to_string();
                let base = match &remote {
                    Some(r) if !base.contains('/') => format!("{r}/{base}"),
                    _ => base,
                };
                let (head, t, b) = (head.clone(), t.clone(), b.clone());
                ws.assist_run(
                    me,
                    window,
                    cx,
                    move |repo| async move {
                        let repo = &repo;
                        let limits = crate::ai::context::Limits::default();
                        let i =
                            match crate::ai::tasks::pr_text::gather(repo, &base, &head, &limits)
                                .await
                            {
                                Ok(i) => Ok(i),
                                Err(_) => {
                                    crate::ai::tasks::pr_text::gather(
                                        repo,
                                        &base_only(&base),
                                        &head,
                                        &limits,
                                    )
                                    .await
                                }
                            }
                            .map_err(|e| super::branches::error_text(&e))?;
                        let req = crate::ai::tasks::pr_text::request(&i);
                        Ok((req, super::ai_assist::Sends::Files(i.diff), ()))
                    },
                    |v, ()| async move { crate::ai::tasks::pr_text::parse(&v) },
                    move |ws, pr, cost, window, cx| {
                        t.update(cx, |i, cx| i.set_value(pr.title.clone(), window, cx));
                        b.update(cx, |i, cx| i.set_value(pr.body.clone(), window, cx));
                        ws.ai_cost_notice(cost, cx);
                    },
                );
            })
        });
        let closing = assist.clone();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let theme = cx.theme().clone();
            let (weak, draft, d2) = (weak.clone(), draft.clone(), draft.clone());
            let (t, b, ba, rv, lb, is) = (
                title_in.clone(),
                body_in.clone(),
                base_in.clone(),
                reviewers_in.clone(),
                labels_in.clone(),
                issues_in.clone(),
            );
            let field = |label: &'static str, el: AnyElement| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .child(div().text_xs().child(label))
                    .child(el)
            };
            let (branch, remote) = (head_label.borrow().clone(), remote.clone());
            let ai_row = assist
                .as_ref()
                .map(|a| a.render("pr-ai", s::AI_MESSAGE, s::AI_PR_TIP, weak.clone(), &theme));
            let (closing, closing2) = (closing.clone(), closing.clone());
            alert
                .title(s::START_PR_TITLE)
                .width(px(560.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .w_full()
                        .child(clip("pr-head", branch.clone()).font_weight(FontWeight::SEMIBOLD))
                        .children(ai_row)
                        .child(field(
                            s::PR_TITLE,
                            Input::new(&t).cleanable(true).into_any_element(),
                        ))
                        .child(field(s::PR_BODY, Textarea::new(&b).into_any_element()))
                        .child(field(
                            s::PR_BASE,
                            Input::new(&ba).cleanable(true).into_any_element(),
                        ))
                        .child(field(
                            s::PR_REVIEWERS,
                            Input::new(&rv).cleanable(true).into_any_element(),
                        ))
                        .child(field(
                            s::PR_LABELS,
                            Input::new(&lb).cleanable(true).into_any_element(),
                        ))
                        .child(field(
                            s::PR_ISSUES,
                            Input::new(&is).cleanable(true).into_any_element(),
                        ))
                        .child(
                            Checkbox::new("pr-draft")
                                .label(s::PR_DRAFT)
                                .checked(draft.get())
                                .on_click(move |c: &bool, window, _| {
                                    d2.set(*c);
                                    window.refresh();
                                }),
                        )
                        .when(needs_push, |d| {
                            d.child(div().text_xs().child(s::PR_WILL_PUSH))
                        }),
                )
                .confirm()
                .ok_text(s::PR_CREATE)
                .ok_variant(ButtonVariant::Primary)
                .cancel_text(s::CANCEL)
                .on_cancel(move |_, _, _| {
                    if let Some(a) = &closing2 {
                        a.cancel();
                    }
                    true
                })
                .on_ok(move |_, window, cx| {
                    if let Some(a) = &closing {
                        a.cancel();
                    }
                    let val =
                        |e: &Entity<InputState>, cx: &App| e.read(cx).value().trim().to_string();
                    let title = val(&t, cx);
                    let body = text::body_with_issues(
                        b.read(cx).value().trim(),
                        &text::issue_numbers(&val(&is, cx)),
                    );
                    let pr = NewPr {
                        head: branch.clone(),
                        base: val(&ba, cx),
                        title,
                        body,
                        draft: draft.get(),
                        reviewers: text::names(&val(&rv, cx)),
                        labels: text::names(&val(&lb, cx)),
                    };
                    let remote = remote.clone();
                    let _ = weak.update(cx, |this, cx| {
                        this.create_pr(pr, needs_push, remote, window, cx)
                    });
                    true
                })
        });
        first.update(cx, |i, cx| i.focus(window, cx));
    }

    fn create_pr(
        &mut self,
        pr: NewPr,
        needs_push: bool,
        remote: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if pr.title.is_empty() || pr.base.is_empty() {
            self.op_error = Some(s::PR_NEEDS_TITLE.into());
            cx.notify();
            return;
        }
        if needs_push && remote.is_none() {
            self.op_error = Some(s::PR_NO_REMOTE.into());
            cx.notify();
            return;
        }
        let Some(gh) = self.gh(cx) else {
            return;
        };
        let shared = Arc::new(std::sync::Mutex::new(String::new()));
        let out = shared.clone();
        self.run_long_full(
            s::CREATING_PR,
            window,
            cx,
            move |repo, progress| async move {
                let (repo, progress) = (&repo, &progress);
                {
                    if needs_push && let Some(remote) = &remote {
                        repo.publish_branch(remote, &pr.head, progress)
                            .await
                            .map_err(|e| super::branches::error_text(&e))?;
                    }
                    let link = gh
                        .create_change_request(&pr)
                        .await
                        .map_err(|e| gh_error(gh.kind(), e))?;
                    if let Ok(mut o) = out.lock() {
                        *o = link;
                    }
                    Ok(())
                }
            },
            move |this, _, cx| {
                let link = shared.lock().map(|l| l.clone()).unwrap_or_default();
                this.op_notice = Some(format!("{} {link}", s::PR_CREATED));
                this.refresh_github(true, cx);
            },
            |this, e, _, _| this.op_error = Some(e),
        );
    }

    // Rendering

    /// A small badge for the graph: `#123` with its checks glyph, for a branch with an open pull
    /// request. Clicking it opens the pull request.
    /// The open pull request one of a row's branch labels is for.
    pub(super) fn pr_of_labels(&self, labels: &[Label]) -> Option<&PullRequest> {
        let st = self.repo.as_ref()?;
        labels.iter().filter(|l| l.acts()).find_map(|l| {
            let name = match l.r#ref.kind {
                RefKind::Branch => l.r#ref.name.as_str(),
                RefKind::Remote => crate::git::refs::split_remote(&l.r#ref.name, &st.remotes)?.1,
                _ => return None,
            };
            st.github.pr_for_branch(name)
        })
    }

    /// The marks before a graph row's message: its checks (N3a) when no pull request badge
    /// already shows them.
    pub(super) fn row_marks(
        &self,
        ix: usize,
        id: &str,
        labels: &[Label],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let st = self.repo.as_ref()?;
        let checks = if self.pr_of_labels(labels).is_some() {
            CheckState::None
        } else {
            st.github.checks_of(id)
        };
        let sig = self.sig_mark(ix, id, cx);
        if checks == CheckState::None && sig.is_none() {
            return None;
        }
        let theme = cx.theme().clone();
        let (glyph, colour, words) = check_look(checks, &theme);
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .children(sig)
                .when(checks != CheckState::None, |d| {
                    d.child(
                        div()
                            .id(("row-checks", ix))
                            .flex_none()
                            .pr_1()
                            .text_color(colour)
                            .child(glyph)
                            .tooltip(crate::ui::menus::tip(format!("{}: {words}", s::CHECKS))),
                    )
                })
                .into_any_element(),
        )
    }

    pub(super) fn pr_badge(
        &self,
        ix: usize,
        labels: &[Label],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let pr = self.pr_of_labels(labels)?;
        let theme = cx.theme().clone();
        let (glyph, colour, words) = check_look(pr.checks(), &theme);
        let number = pr.number;
        let tip = format!("#{} {} ({words})", pr.number, pr.title);
        Some(
            crate::ui::pattern::badge(("pr-badge", ix), cx)
                .cursor_pointer()
                .child(format!("#{number}"))
                .when(!glyph.is_empty(), |d| {
                    d.child(div().text_color(colour).child(glyph))
                })
                .tooltip(crate::ui::menus::tip(tip.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_pr(number, cx);
                }))
                .into_any_element(),
        )
    }

    /// The current branch's checks in the toolbar: their state, and a menu to view each run's
    /// logs or re-run its failed jobs.
    pub(super) fn render_checks_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let runs = self.repo.as_ref()?.github.head_runs.clone();
        if runs.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let state = forge_api::rollup(runs.iter().map(Run::check_state));
        let (glyph, colour, words) = check_look(state, &theme);
        let weak = cx.entity().downgrade();
        let first_url = runs
            .iter()
            .find(|r| r.check_state() == CheckState::Fail)
            .unwrap_or(&runs[0])
            .url
            .clone();
        let busy = self.busy;
        Some(
            crate::ui::button::split("checks", crate::ui::button::Size::Regular)
                .button(
                    crate::ui::button::split_part("checks-main")
                        .label(format!("{glyph} {}", s::CHECKS_BUTTON))
                        .text_color(colour)
                        .tooltip(words)
                        .on_click(move |_, _, cx| cx.open_url(&first_url)),
                )
                .dropdown_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                    let mut menu = menu;
                    for r in &runs {
                        let url = r.url.clone();
                        let g = check_glyph(r.check_state());
                        menu = menu.item(
                            PopupMenuItem::new(format!("{} {} {}", s::VIEW_LOGS, r.pipeline, g))
                                .on_click(move |_, _, cx| cx.open_url(&url)),
                        );
                    }
                    let failed: Vec<Run> = runs
                        .iter()
                        .filter(|r| r.check_state() == CheckState::Fail)
                        .cloned()
                        .collect();
                    if !failed.is_empty() {
                        menu = menu.separator();
                    }
                    for r in failed {
                        let weak = weak.clone();
                        menu = menu.item(
                            PopupMenuItem::new(format!("{} {}", s::RERUN_FAILED, r.pipeline))
                                .disabled(busy)
                                .on_click(move |_, window, cx| {
                                    let _ = weak.update(cx, |this, cx| {
                                        this.rerun_failed(r.clone(), window, cx)
                                    });
                                }),
                        );
                    }
                    menu
                }))
                .into_any_element(),
        )
    }

    /// The PULL REQUESTS and ISSUES sections of the left panel.
    pub(super) fn render_github_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let Some(state) = self.repo.as_ref() else {
            return Vec::new();
        };
        let g = &state.github;
        let header = |title: String, id: &'static str, cx: &mut Context<Self>| {
            let (key, icon) = if id == "gh-pr-head" {
                ("prs", crate::ui::icons::PULL_REQUEST)
            } else {
                ("issues", crate::ui::icons::ISSUE)
            };
            self.section_header(key, icon, title, cx)
                .when(id == "gh-pr-head", |d| {
                    d.child(crate::ui::toolbar::pointer(
                        crate::ui::button::ghost("gh-refresh", crate::ui::button::Size::Small)
                            .icon(crate::ui::icons::REFRESH)
                            .tooltip(s::GH_REFRESH_TIP)
                            .disabled(g.loading)
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_github(true, cx))),
                        !(g.loading),
                    ))
                })
        };
        // Not a GitHub repository: no pull request section at all, rather than a note saying so.
        if matches!(
            &g.availability,
            Some(other) if !matches!(
                other,
                Availability::Ready { .. } | Availability::Missing | Availability::SignedOut
            )
        ) {
            return Vec::new();
        }
        let mut out: Vec<AnyElement> = Vec::new();
        let filtered = g.filtered(self.pr_filter);
        out.push(
            header(
                format!("{} ({})", s::PULL_REQUESTS, g.prs.len()),
                "gh-pr-head",
                cx,
            )
            .into_any_element(),
        );
        let note =
            |id: &'static str, text: &'static str| crate::ui::pattern::note(id, text, &theme);
        match &g.availability {
            None => {
                out.push(crate::ui::pattern::loading(s::GH_LOADING, cx).into_any_element());
                return out;
            }
            Some(Availability::Ready { .. }) => {}
            Some(other) => {
                let missing = matches!(other, Availability::Missing);
                let git_login = self.forge_capabilities().git_credentials;
                let text = if git_login {
                    s::FORGE_GIT_LOGIN_NEEDED
                } else if missing {
                    s::GH_MISSING
                } else {
                    s::GH_SIGNED_OUT
                };
                let action = if git_login {
                    crate::ui::button::secondary("forge-git-login", crate::ui::button::Size::Small)
                        .label(s::FORGE_GIT_LOGIN_CHOOSE)
                        .on_click(cx.listener(|this, _, w, cx| this.open_git_login_settings(w, cx)))
                } else if missing {
                    crate::ui::button::secondary("gh-recheck", crate::ui::button::Size::Small)
                        .label(s::GH_CHECK_AGAIN)
                        .on_click(cx.listener(|this, _, _, cx| this.recheck_github(cx)))
                } else {
                    crate::ui::button::secondary("gh-open-accounts", crate::ui::button::Size::Small)
                        .label(s::SI_TITLE)
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.open_sign_in(Some(super::signin_dialog::After::GitHub), w, cx)
                        }))
                };
                out.push(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Warning, cx)
                        .flex_col()
                        .items_start()
                        .gap_1()
                        .px_2()
                        .radius_box()
                        .child(div().text_xs().child(text))
                        .child(crate::ui::toolbar::pointer(action, true))
                        .into_any_element(),
                );
                return out;
            }
        }
        let filter_button = |id: &'static str,
                             label: &'static str,
                             tip: &'static str,
                             f: PrFilter,
                             cx: &mut Context<Self>| {
            // One of a group: the shared `choice` look (the chosen one primary), like Path / Tree.
            crate::ui::button::choice(id, self.pr_filter == f, crate::ui::button::Size::Small)
                .label(label)
                .tooltip(tip)
                .on_click(cx.listener(move |this, _, _, cx| this.set_pr_filter(f, cx)))
        };
        out.push(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .px_1()
                .child(filter_button(
                    "prf-assigned",
                    s::PR_ASSIGNED,
                    s::PR_ASSIGNED_TIP,
                    PrFilter::Assigned,
                    cx,
                ))
                .child(filter_button(
                    "prf-review",
                    s::PR_REVIEW,
                    s::PR_REVIEW_TIP,
                    PrFilter::ReviewRequested,
                    cx,
                ))
                .child(filter_button(
                    "prf-all",
                    s::PR_ALL,
                    s::PR_ALL_TIP,
                    PrFilter::All,
                    cx,
                ))
                .into_any_element(),
        );
        let mut age = g
            .updated
            .map(|u| age_text(github_state::age(u.elapsed())))
            .unwrap_or_default();
        if g.loading && g.updated.is_none() {
            age = s::GH_LOADING.into();
        }
        if !age.is_empty() {
            out.push(
                clip("gh-age", age)
                    .px_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .into_any_element(),
            );
        }
        if let Some(e) = &g.error {
            out.push(
                clip("gh-error", e.clone())
                    .px_2()
                    .text_xs()
                    .text_color(theme.danger)
                    .into_any_element(),
            );
        }
        if filtered.is_empty() && g.updated.is_some() {
            out.push(note("gh-no-prs", s::NO_PRS).into_any_element());
        }
        let open = self.pr_view.as_ref().map(|v| v.number);
        let filtered = if self.section_open("prs") {
            filtered
        } else {
            Vec::new()
        };
        for (i, pr) in filtered.into_iter().enumerate() {
            out.push(self.pr_row(i, pr, open == Some(pr.number), cx));
        }

        out.push(
            header(
                format!("{} ({})", s::ISSUES, g.issues.len()),
                "gh-issue-head",
                cx,
            )
            .into_any_element(),
        );
        if g.issues.is_empty() && g.updated.is_some() {
            out.push(note("gh-no-issues", s::NO_ISSUES).into_any_element());
        }
        let issues: &[forge_api::Issue] = if self.section_open("issues") {
            &g.issues
        } else {
            &[]
        };
        for (i, depth) in crate::app::github_state::issue_tree(issues) {
            let issue = &issues[i];
            let url = issue.url.clone();
            let (u1, u2, n) = (url.clone(), url.clone(), issue.number);
            out.push(
                div()
                    .id(("issue", i))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .pl(px(8. + 12. * depth as f32))
                    .radius_row()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.list_hover))
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!("#{n}")),
                    )
                    .child(clip(("issue-title", i), issue.title.clone()).flex_1())
                    .on_click(move |_, _, cx| cx.open_url(&url))
                    .context_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                        let (a, b) = (u1.clone(), u2.clone());
                        menu.item(
                            crate::ui::menus::item(s::OPEN_IN_BROWSER)
                                .on_click(move |_, _, cx| cx.open_url(&a)),
                        )
                        .item(
                            crate::ui::menus::item(s::COPY_LINK).on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(b.clone()))
                            }),
                        )
                        .item(
                            crate::ui::menus::item(s::COPY_CLOSES).on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(format!(
                                    "Closes #{n}"
                                )))
                            }),
                        )
                    }))
                    .into_any_element(),
            );
        }
        out
    }

    fn pr_row(
        &self,
        i: usize,
        pr: &PullRequest,
        active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let (glyph, colour, check_words) = check_look(pr.checks(), &theme);
        let mut tip = format!(
            "#{} {}\n{} {}",
            pr.number,
            pr.title,
            s::PR_BY,
            pr.author.login
        );
        if pr.is_draft {
            tip.push_str(&format!("\n{}", s::DRAFT));
        }
        tip.push_str(&format!("\n{check_words}"));
        if let Some(r) = review_words(&pr.review_decision) {
            tip.push_str(&format!("\n{r}"));
        }
        let number = pr.number;
        let url = pr.url.clone();
        let weak = cx.entity().downgrade();
        div()
            .id(("pr", i))
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .radius_row()
            .cursor_pointer()
            .when(active, |d| d.bg(theme.list_active))
            .hover(|d| d.bg(theme.list_hover))
            .child(div().flex_none().w(px(10.)).text_color(colour).child(glyph))
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("#{number}")),
            )
            .child(
                clip_with_tip(("pr-title", i), pr.title.clone(), tip)
                    .flex_1()
                    .when(pr.is_draft, |d| d.text_color(theme.muted_foreground)),
            )
            .when(pr.is_draft, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(s::DRAFT),
                )
            })
            .when(pr.review_decision == "APPROVED", |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.success)
                        .child("✓"),
                )
            })
            .when(pr.review_decision == "CHANGES_REQUESTED", |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.danger)
                        .child("±"),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.open_pr(number, cx)))
            .context_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                let (w1, w2, u1, u2) = (weak.clone(), weak.clone(), url.clone(), url.clone());
                menu.item(
                    crate::ui::menus::item(s::OPEN_PR).on_click(move |_, _, cx| {
                        let _ = w1.update(cx, |this, cx| this.open_pr(number, cx));
                    }),
                )
                .item(
                    crate::ui::menus::item(s::CHECKOUT_PR).on_click(move |_, window, cx| {
                        let _ = w2.update(cx, |this, cx| this.checkout_pr(number, window, cx));
                    }),
                )
                .item(
                    crate::ui::menus::item(s::OPEN_IN_BROWSER)
                        .on_click(move |_, _, cx| cx.open_url(&u1)),
                )
                .item(
                    crate::ui::menus::item(s::COPY_LINK).on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(u2.clone()))
                    }),
                )
            }))
            .into_any_element()
    }

    /// The pull request in the centre: header and actions, description, reviewers, checks,
    /// commits and files (each opening in the diff view once its commits are here).
    pub(super) fn render_pr(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let view = self.pr_view.as_ref().expect("pull request open");
        let number = view.number;
        let busy = self.busy || self.progress.is_some();
        let mut pane = div()
            .id("pr-view")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scrollbar()
            .p_3()
            .flex()
            .flex_col()
            .gap_2();
        let close = crate::ui::button::icon("pr-close", crate::ui::icons::CLOSE, s::CLOSE, false)
            .on_click(cx.listener(|this, _, _, cx| this.close_pr(cx)));
        let Some(d) = view.detail.as_ref() else {
            let text = view.error.clone().unwrap_or_else(|| s::PR_LOADING.into());
            return pane
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(if view.error.is_some() {
                            div().flex_1().child(text)
                        } else {
                            crate::ui::pattern::loading(text, cx).flex_1()
                        })
                        .child(close),
                )
                .into_any_element();
        };
        let heading = |t: &'static str| {
            div()
                .pt_2()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(t)
        };
        // Header.
        let mut meta = format!(
            "{} {}  ·  {} {} ← {}",
            s::PR_BY,
            d.author.login,
            s::PR_INTO,
            d.base_branch,
            d.head_branch
        );
        if d.from_fork {
            meta.push_str(&format!(" ({})", s::PR_FROM_FORK));
        }
        if let Some(r) = review_words(&d.review_decision) {
            meta.push_str(&format!("  ·  {r}"));
        }
        let url = d.url.clone();
        let draft = d.is_draft;
        pane = pane
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.login_face(&d.author.login, px(28.), &theme))
                    .child(
                        clip("pr-heading", format!("#{} {}", d.number, d.title))
                            .flex_1()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .when(draft, |el| {
                        el.child(
                            div()
                                .flex_none()
                                .px_1()
                                .radius_row()
                                .border_1()
                                .border_color(theme.border)
                                .text_xs()
                                .child(s::DRAFT),
                        )
                    })
                    .child(close),
            )
            .child(
                clip("pr-meta", meta)
                    .text_xs()
                    .text_color(theme.muted_foreground),
            );
        // Actions.
        let caps = self.forge_capabilities();
        let weak = cx.entity().downgrade();
        let act = |id: &'static str,
                   label: &'static str,
                   f: fn(&mut Tab, u64, &mut Window, &mut Context<Tab>)| {
            let weak = weak.clone();
            crate::ui::button::secondary(id, crate::ui::button::Size::Small)
                .label(label)
                .disabled(busy)
                .on_click(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| f(this, number, window, cx));
                })
        };
        pane = pane.child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(act("pr-checkout", s::CHECKOUT_PR, Tab::checkout_pr))
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("pr-browser", crate::ui::button::Size::Small)
                        .label(s::OPEN_IN_BROWSER)
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                    true,
                ))
                .child(act("pr-merge", s::MERGE_PR, Tab::merge_pr_dialog).disabled(busy || draft))
                .child(if draft {
                    act("pr-ready", s::MARK_READY, |t, n, w, cx| {
                        t.set_pr_draft(n, false, w, cx)
                    })
                } else {
                    act("pr-draft", s::TO_DRAFT, |t, n, w, cx| {
                        t.set_pr_draft(n, true, w, cx)
                    })
                })
                .child(act("pr-comment", s::COMMENT, Tab::comment_pr))
                // N3a: approve and request changes follow the provider's capabilities.
                .when(caps.reviews, |d| {
                    d.child(act("pr-approve", s::APPROVE, |t, n, w, cx| {
                        t.review_pr(n, ReviewKind::Approve, w, cx)
                    }))
                })
                .when(caps.reviews && caps.request_changes, |d| {
                    d.child(act("pr-changes", s::REQUEST_CHANGES, |t, n, w, cx| {
                        t.review_pr(n, ReviewKind::RequestChanges, w, cx)
                    }))
                }),
        );
        if let Some(e) = &view.error {
            pane = pane.child(div().text_color(theme.danger).child(e.clone()));
        }
        // Description.
        let lines = text::markdown_lite(&d.body);
        pane = pane.child(heading(s::PR_BODY));
        if lines.is_empty() {
            pane = pane.child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::DESCRIPTION_NONE),
            );
        }
        let mut body = div().flex().flex_col().min_w_0();
        for line in lines {
            body = body.child(match line {
                Line::Heading(t) => div().pt_1().font_weight(FontWeight::SEMIBOLD).child(t),
                Line::Bullet(t) => div()
                    .flex()
                    .gap_1()
                    .child(div().flex_none().child("•"))
                    .child(div().min_w_0().child(t)),
                Line::Code(t) => div()
                    .px_2()
                    .bg(theme.muted)
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(t),
                Line::Text(t) => div().min_w_0().child(t),
                Line::Blank => div().h_2(),
            });
        }
        pane = pane.child(body);
        // Reviewers and labels.
        pane = pane.child(heading(s::REVIEWERS));
        if d.reviews.is_empty() && d.review_requests.is_empty() {
            pane = pane.child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::NO_REVIEWERS),
            );
        }
        for (i, r) in d.reviews.iter().enumerate() {
            let words = match r.state.as_str() {
                "APPROVED" => s::REVIEW_APPROVED.to_string(),
                "CHANGES_REQUESTED" => s::REVIEW_CHANGES.to_string(),
                other => other.to_lowercase().replace('_', " "),
            };
            pane = pane.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.login_face(&r.author.login, px(18.), &theme))
                    .child(
                        clip(
                            ("pr-reviewer", i),
                            format!("{}  ·  {words}", r.author.login),
                        )
                        .flex_1(),
                    ),
            );
        }
        for (i, r) in d.review_requests.iter().enumerate() {
            pane = pane.child(
                clip(
                    ("pr-requested", i),
                    format!("{}  ·  {}", r.who(), s::REVIEW_PENDING),
                )
                .text_color(theme.muted_foreground),
            );
        }
        if !d.labels.is_empty() {
            let names: Vec<&str> = d.labels.iter().map(|l| l.as_str()).collect();
            pane = pane
                .child(heading(s::LABELS))
                .child(clip("pr-labels", names.join(", ")));
        }
        // Checks.
        pane = pane.child(heading(s::CHECKS));
        if view.checks.is_empty() {
            pane = pane.child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::CHECKS_NONE),
            );
        }
        for (i, c) in view.checks.iter().enumerate() {
            let (glyph, colour, words) = check_look(c.check_state(), &theme);
            let link = c.link.clone();
            let name = if c.pipeline.is_empty() {
                c.name.clone()
            } else {
                format!("{} / {}", c.pipeline, c.name)
            };
            pane = pane.child(
                div()
                    .id(("pr-check", i))
                    .flex()
                    .items_center()
                    .gap_2()
                    .radius_row()
                    .when(!link.is_empty(), |d| {
                        d.cursor_pointer().hover(|d| d.bg(theme.list_hover))
                    })
                    .child(div().flex_none().w(px(12.)).text_color(colour).child(glyph))
                    .child(
                        clip_with_tip(
                            ("pr-check-name", i),
                            name.clone(),
                            format!("{name}: {words}"),
                        )
                        .flex_1(),
                    )
                    .on_click(move |_, _, cx| {
                        if !link.is_empty() {
                            cx.open_url(&link)
                        }
                    }),
            );
        }
        // Commits.
        pane = pane.child(heading(s::COMMITS));
        for (i, c) in d.commits.iter().enumerate() {
            let who = c
                .authors
                .first()
                .map(|a| {
                    if a.login.is_empty() {
                        a.name.clone()
                    } else {
                        a.login.clone()
                    }
                })
                .unwrap_or_default();
            let oid = c.id.clone();
            pane = pane.child(
                div()
                    .id(("pr-commit-row", i))
                    .flex()
                    .items_center()
                    .gap_2()
                    .radius_row()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.list_hover))
                    .tooltip(crate::ui::menus::tip(s::SHOW_IN_GRAPH))
                    .on_click(cx.listener(move |this, _, _, cx| this.jump_to_rev(oid.clone(), cx)))
                    .child(
                        div()
                            .flex_none()
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(c.id.chars().take(8).collect::<String>()),
                    )
                    .child(clip(("pr-commit", i), c.subject.clone()).flex_1())
                    .child(
                        clip(("pr-commit-by", i), who)
                            .flex_shrink(1.)
                            .max_w(px(140.))
                            .text_xs()
                            .text_color(theme.muted_foreground),
                    ),
            );
        }
        // N3a: comments on lines.
        if caps.inline_comments {
            pane = pane.child(heading(s::LINE_COMMENTS));
            pane = pane.children(self.render_line_comments(view, &theme, cx));
        }
        // Files.
        pane = pane.child(heading(s::FILES_CHANGED));
        if view.needs_fetch {
            pane = pane.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .child(s::PR_FILES_NOT_LOCAL),
                    )
                    .child(act("pr-fetch", s::PR_GET_COMMITS, Tab::fetch_pr_commits)),
            );
        }
        let stats: HashMap<&str, (u64, u64)> = d
            .files
            .iter()
            .map(|f| (f.path.as_str(), (f.additions, f.deletions)))
            .collect();
        match &view.files {
            Some(files) => {
                for (i, f) in files.iter().enumerate() {
                    let src = PatchSource::Range {
                        base: d.base_sha.clone(),
                        head: d.head_sha.clone(),
                        file: f.clone(),
                    };
                    let stat = stats
                        .get(f.path.as_str())
                        .map(|(a, r)| format!("+{a} −{r}"))
                        .unwrap_or_default();
                    pane = pane.child(
                        div()
                            .id(("pr-file", i))
                            .flex()
                            .items_center()
                            .gap_2()
                            .radius_row()
                            .cursor_pointer()
                            .hover(|d| d.bg(theme.list_hover))
                            .child(crate::ui::status::mark(&f.status.to_string(), &theme))
                            .child(clip(("pr-file-path", i), f.path.clone()).flex_1())
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(stat),
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.open_diff(src.clone(), cx)),
                            ),
                    );
                }
            }
            None => {
                for (i, f) in d.files.iter().enumerate() {
                    pane = pane.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(clip(("pr-file-path", i), f.path.clone()).flex_1())
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("+{} −{}", f.additions, f.deletions)),
                            ),
                    );
                }
            }
        }
        pane.into_any_element()
    }
}

/// `origin/main` -> `main`, for a repo where the remote-tracking branch is missing.
fn base_only(s: &str) -> String {
    s.split_once('/')
        .map(|(_, b)| b.to_string())
        .unwrap_or_else(|| s.to_string())
}

/// The ref menu's "Start a pull request…" item.
/// The words for a forge kind.
pub(super) fn forge_name(kind: forge_api::ForgeKind) -> &'static str {
    match kind {
        forge_api::ForgeKind::GitHub => s::FORGE_GITHUB,
        forge_api::ForgeKind::GitLab => s::FORGE_GITLAB,
        forge_api::ForgeKind::AzureDevOps => s::FORGE_AZURE,
        forge_api::ForgeKind::Gitea => s::FORGE_GITEA,
        forge_api::ForgeKind::Bitbucket => s::FORGE_BITBUCKET,
        forge_api::ForgeKind::Plain => s::FORGE_PLAIN,
    }
}

/// "origin: GitHub (github.com) · backup: Plain git", for the repository's settings.
pub(super) fn remote_forges_text(remotes: &[(String, forge_api::RemoteForge)]) -> String {
    if remotes.is_empty() {
        return s::FORGE_NO_REMOTES.into();
    }
    remotes
        .iter()
        .map(|(name, f)| match &f.host {
            Some(h) => format!("{name}: {} ({h})", forge_name(f.kind)),
            None => format!("{name}: {}", forge_name(f.kind)),
        })
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

pub(super) fn start_pr_item(weak: &WeakEntity<Tab>, branch: &str, enabled: bool) -> PopupMenuItem {
    let (weak, branch) = (weak.clone(), branch.to_string());
    crate::ui::menus::item(s::START_PR)
        .disabled(!enabled)
        .on_click(move |_, window, cx| {
            let _ = weak.update(cx, |this, cx| {
                this.start_pull_request(branch.clone(), window, cx)
            });
        })
}
