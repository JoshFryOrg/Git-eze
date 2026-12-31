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
use crate::forge::github::text;
use crate::forge::{
    self as forge_api, Availability, ChangeRequest as PullRequest, CheckRun as Run, CheckState,
    Forge, MergeMethod, NewChangeRequest as NewPr, Problem, ReviewKind,
};
use crate::forge::{ChangeRequestDetail as PrDetail, Check};
use crate::git::GitError;
use crate::ui::labels::clip_with_tip;
mod composer;
mod dialogs;
mod issue;
mod logs;
mod pending;
mod pickers;
mod pictures;
mod pr;
mod views;
pub(super) use composer::comment_box;
pub(super) use issue::IssueView;
pub(super) use logs::LogView;
pub(super) use pr::PrTab;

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
    /// Its conversation: comments and reviews, oldest first.
    pub timeline: Vec<forge_api::TimelineItem>,
    /// The tab shown (D2).
    pub tab: PrTab,
    /// The commits whose whole message is unfolded, by id.
    pub unfolded: std::collections::HashSet<String>,
    /// The newest CI run of each pipeline for its head commit, for Re-run failed.
    pub runs: Vec<Run>,
    /// The ways the repository allows merging (the merge dialog offers only these).
    pub merge_methods: Vec<MergeMethod>,
    /// How many commits of its base an open one does not have, where it can be brought up to date.
    pub behind: Option<u64>,
}

/// What one background read found.
struct GhRead {
    availability: Availability,
    lists: Option<Result<Lists, GitError>>,
}

struct Lists {
    /// Change requests of yours that were merged since the last read (N3b).
    merged: Vec<notify::Notice>,
    /// Branches here found to be merged.
    done: Vec<crate::git::tidy::Merged>,
    /// The branches it could say merged or not about.
    answered: Vec<crate::app::github_state::BranchAsStood>,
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
    (check_glyph(c), colour, words.get())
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
        "APPROVED" => Some(s::REVIEW_APPROVED.get()),
        "CHANGES_REQUESTED" => Some(s::REVIEW_CHANGES.get()),
        "REVIEW_REQUIRED" => Some(s::REVIEW_REQUIRED.get()),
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

pub(super) fn gh_error(kind: forge_api::ForgeKind, e: GitError) -> String {
    if let GitError::Failed {
        command, stderr, ..
    } = &e
        && kind == forge_api::ForgeKind::GitHub
        && let Some(refused) = super::signin_dialog::refusal_text(command, stderr)
    {
        return refused;
    }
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
        #[cfg(test)]
        if let Some(f) = &self.test_forge {
            return f.capabilities();
        }
        self.repo
            .as_ref()
            .map_or(forge_api::Capabilities::NONE, |s| {
                s.forge.kind.capabilities()
            })
    }

    /// The forge backend for the open repo, when origin has a provider with change requests.
    pub(super) fn gh(&self, cx: &App) -> Option<Arc<dyn Forge>> {
        #[cfg(test)]
        if let Some(f) = &self.test_forge {
            return Some(f.clone());
        }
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
        let refs = state.refs.clone();
        let ask = state.github.to_ask(&refs);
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
                    let mut done = Vec::new();
                    let mut answered = Vec::new();
                    for branch in ask {
                        let Ok(found) = gh.merged_from(&branch.0).await else {
                            continue;
                        };
                        answered.push(branch);
                        if let Some(p) = found {
                            done.push(crate::git::tidy::Merged {
                                number: p.number,
                                branch: p.head_branch,
                                base: p.base_branch,
                                head: p.head_sha,
                            });
                        }
                    }
                    Ok(Lists {
                        done,
                        answered,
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
                        g.merged
                            .retain(|m| !l.done.iter().any(|d| d.branch == m.branch));
                        g.merged.extend(l.done);
                        g.answered(l.answered);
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
                        Problem::Other(t) => g.read_failed(Instant::now(), t),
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

    /// Where a clicked link in a pull request or issue body goes: a pull request or issue of
    /// this repository opens in the app, a user's page and web addresses in the browser.
    pub(super) fn link_router(&self, cx: &mut Context<Self>) -> crate::ui::markdown::OnRoute {
        let weak = cx.entity().downgrade();
        Arc::new(move |route, window, cx| {
            let _ = weak.update(cx, |this, cx| this.follow_link(route, window, cx));
        })
    }

    pub(super) fn follow_link(
        &mut self,
        route: crate::app::markdown::Route,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::app::markdown::{Route, web_origin};
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let g = &state.github;
        match route {
            Route::Web(u) if crate::ui::markdown::is_web(&u) => cx.open_url(&u),
            Route::Web(_) => {}
            Route::Ref(n) | Route::MergeRequest(n) | Route::WorkItem(n) => {
                if g.issues.iter().any(|i| i.number == n) && !g.prs.iter().any(|p| p.number == n) {
                    self.open_issue(n, cx);
                } else if g.prs.iter().any(|p| p.number == n) {
                    self.open_pr(n, cx);
                } else if self.forge_capabilities().issues {
                    // Not in the lists (closed, or past the first page): the issue view reads
                    // it, and says so if it is a pull request instead.
                    self.open_issue(n, cx);
                } else {
                    self.open_pr(n, cx);
                }
            }
            Route::User(login) => {
                let page = g
                    .prs
                    .first()
                    .map(|p| p.url.clone())
                    .or_else(|| g.issues.first().map(|i| i.url.clone()))
                    .or_else(|| {
                        self.pr_view
                            .as_ref()
                            .and_then(|v| v.detail.as_ref())
                            .map(|d| d.url.clone())
                    });
                if let Some(origin) = page.as_deref().and_then(web_origin) {
                    cx.open_url(&format!("{origin}/{login}"));
                }
            }
        }
    }

    pub(super) fn open_pr(&mut self, number: u64, cx: &mut Context<Self>) {
        let Some(gh) = self.gh(cx) else {
            return;
        };
        self.close_diff(cx);
        self.issue_view = None;
        self.log_view = None;
        self.pr_view = Some(PrView {
            number,
            detail: None,
            checks: Vec::new(),
            error: None,
            files: None,
            needs_fetch: false,
            comments: Vec::new(),
            timeline: Vec::new(),
            tab: PrTab::default(),
            unfolded: Default::default(),
            runs: Vec::new(),
            merge_methods: Vec::new(),
            behind: None,
        });
        self.load_pr(gh, number, cx);
        self.load_forge_meta(cx);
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
                let timeline = if gh.capabilities().timeline {
                    gh.timeline(number).await.unwrap_or_default()
                } else {
                    Vec::new()
                };
                let runs = if gh.capabilities().check_reruns && !detail.from_fork {
                    gh.runs(&detail.head_branch, &detail.head_sha)
                        .await
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let methods = if gh.capabilities().merge {
                    gh.merge_methods().await.unwrap_or_default()
                } else {
                    Vec::new()
                };
                let behind = match detail.state == forge_api::state::OPEN {
                    true => gh.behind(&detail).await.ok().flatten(),
                    false => None,
                };
                let extra = (runs, methods, behind);
                Ok::<_, GitError>((detail, checks, comments, timeline, extra))
            }
            .await;
            let result = match result {
                Ok((detail, checks, comments, timeline, runs)) => {
                    let local = repo.has_commit(&detail.head_sha).await
                        && repo.has_commit(&detail.base_sha).await;
                    let files = if local {
                        repo.range_files(&detail.base_sha, &detail.head_sha)
                            .await
                            .ok()
                    } else {
                        None
                    };
                    Ok((detail, checks, files, comments, timeline, runs))
                }
                Err(e) => Err(e),
            };
            let _ = this.update(cx, |this, cx| {
                let Some(view) = this.pr_view.as_mut().filter(|v| v.number == number) else {
                    return;
                };
                match result {
                    Ok((detail, checks, files, comments, timeline, (runs, methods, behind))) => {
                        view.behind = behind;
                        view.runs = runs;
                        view.merge_methods = methods;
                        view.comments = comments;
                        view.timeline = timeline;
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
        if let (Some(gh), Some(n)) = (self.gh(cx), self.issue_view.as_ref().map(|v| v.number)) {
            self.load_issue(gh, n, cx);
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
        self.doing(s::SENDING, "");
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

    pub(super) fn set_pr_draft(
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
    pub(super) fn fetch_pr_commits(
        &mut self,
        number: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    /// A dialog with one multi-line text box; `required` refuses an empty text.
    pub(super) fn text_dialog(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        words: (&'static str, &'static str, &'static str),
        required: Option<&'static str>,
        on_ok: impl Fn(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.text_dialog_filled(window, cx, words, required, None, on_ok);
    }

    pub(super) fn comment_pr(&mut self, number: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.text_dialog(
            window,
            cx,
            (
                s::COMMENT_TITLE.get(),
                s::COMMENT_PLACEHOLDER.get(),
                s::SEND.get(),
            ),
            Some(s::COMMENT_PLACEHOLDER.get()),
            move |this, body, w, cx| {
                this.gh_action(w, cx, s::GH_DONE.into(), move |gh| async move {
                    gh.comment(number, &body).await
                })
            },
        );
    }

    fn rerun_failed(&mut self, run: Run, window: &mut Window, cx: &mut Context<Self>) {
        let done = crate::msg!("rerun-started-pipeline", pipeline = run.pipeline);
        self.gh_action(window, cx, done, move |gh| async move {
            gh.rerun_failed(run.id).await
        });
    }

    // Start a pull request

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
                            .tooltip(crate::ui::menus::tip(crate::msg!("checks-words", words))),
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
                .debug_selector(|| format!("pr-badge-{number}"))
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
                        .label(crate::msg!("checks-button-glyph", glyph))
                        .text_color(colour)
                        .tooltip(words)
                        .on_click(move |_, _, cx| cx.open_url(&first_url)),
                )
                .dropdown_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                    let mut menu = menu;
                    for r in &runs {
                        let (run, w) = (r.clone(), weak.clone());
                        let g = check_glyph(r.check_state());
                        menu = menu.item(
                            PopupMenuItem::new(crate::msg!(
                                "view-logs-pipeline-g",
                                pipeline = r.pipeline,
                                g
                            ))
                            .on_click(move |_, _, cx| {
                                let _ = w.update(cx, |this, cx| this.open_run_log(run.clone(), cx));
                            }),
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
                            PopupMenuItem::new(crate::msg!(
                                "rerun-failed-pipeline",
                                pipeline = r.pipeline
                            ))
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
        forge_api::ForgeKind::GitHub => s::FORGE_GITHUB.get(),
        forge_api::ForgeKind::GitLab => s::FORGE_GITLAB.get(),
        forge_api::ForgeKind::AzureDevOps => s::FORGE_AZURE.get(),
        forge_api::ForgeKind::Gitea => s::FORGE_GITEA.get(),
        forge_api::ForgeKind::Bitbucket => s::FORGE_BITBUCKET.get(),
        forge_api::ForgeKind::Plain => s::FORGE_PLAIN.get(),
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
