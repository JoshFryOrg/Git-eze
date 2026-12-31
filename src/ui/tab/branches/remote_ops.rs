//! Fetch, pull, push, clone and the background fetch.

use super::super::history::{explain, shows_as_error};
use super::super::signin_dialog::After;
use super::super::signin_git::CloneAsk;
use super::*;

/// How soon after opening a repository its remotes are first fetched in the background.
const FIRST_FETCH: Duration = Duration::from_secs(10);
/// A tab that is not in front is fetched once in this many rounds.
const BEHIND_ROUNDS: u32 = 5;
/// The least wait after a background fetch the server refused.
const AFTER_REFUSAL: Duration = Duration::from_secs(30 * 60);

impl Tab {
    pub(in crate::ui::tab) fn fetch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_long_full(
            s::FETCHING,
            window,
            cx,
            move |r, p| async move {
                let fetched = r.fetch_all(Mode::User, &p).await;
                fetched.map_err(|e| error_text(&e))
            },
            |this, _, cx| {
                this.refresh_remote_tags(cx);
                this.refresh_github(true, cx);
            },
            |this, e, w, cx| {
                if !this.signin_after_failure(&e, After::Fetch, w, cx) {
                    this.op_error = Some(e);
                }
            },
        );
    }

    pub(in crate::ui::tab) fn pull(
        &mut self,
        mode: PullMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.pull_mode != mode {
            self.settings.pull_mode = mode;
            super::app_state::update_settings(cx, |s| s.pull_mode = mode);
        }
        let submodules = self.settings.update_submodules;
        self.run_long_full(
            s::PULLING,
            window,
            cx,
            move |r, p| async move {
                let (r, p) = (&r, &p);
                // A pull refused because something is already paused is an error; one that stops
                // for conflicts of its own is not.
                let paused = matches!(r.in_progress().await, Ok(Some(_)));
                if let Err(e) = r.pull_with_submodules(mode, submodules, p).await {
                    return Err(if branch_ops::is_diverged_error(&e) {
                        s::PULL_DIVERGED.to_string()
                    } else if paused {
                        error_text(&e)
                    } else {
                        explain(r, e).await
                    });
                }
                // LFS files of the new commits, with their own progress (a no-op when the
                // checkout's filter already fetched them).
                if r.uses_lfs() && r.lfs_version().await.is_some() {
                    r.lfs_pull(p).await.map_err(|e| error_text(&e))?;
                }
                Ok(())
            },
            |this, _, cx| this.refresh_remote_tags(cx),
            move |this, e, w, cx| {
                if shows_as_error(&e) && !this.signin_after_failure(&e, After::Pull(mode), w, cx) {
                    this.op_error = Some(e);
                }
            },
        );
    }

    /// Let git use its own saved login first. Optional provider sign-in follows a successful
    /// push, and is never a condition for git to push.
    pub(in crate::ui::tab) fn push(
        &mut self,
        force: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // No remote yet: publish it (create on GitHub or add an address), then push.
        if self.repo.as_ref().is_some_and(|s| s.remotes.is_empty()) {
            self.open_publish(false, window, cx);
            return;
        }
        self.push_with(force, false, window, cx);
    }

    /// Ask once for this repository, after git has already completed the user's push.
    pub(in crate::ui::tab) fn offer_push_signin(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(st) = self.repo.as_ref() else { return };
        let prefs = app_state::settings(cx).repo(&st.repo.root);
        if !offer_signin_after_push(
            st.forge.kind == crate::forge::ForgeKind::GitHub,
            self.needs_sign_in(cx),
            prefs.push_signin_offered,
        ) {
            return;
        }
        let root = st.repo.root.clone();
        app_state::update_settings(cx, |settings| {
            settings.update_repo(&root, |prefs| prefs.push_signin_offered = true)
        });
        self.settings = app_state::settings(cx).clone();
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let weak = weak.clone();
            dialog.title(s::PUSH_SIGNIN_OFFER).footer(
                crate::ui::pattern::dialog_footer()
                    .child(
                        crate::ui::button::secondary(
                            "push-signin-later",
                            crate::ui::button::Size::Regular,
                        )
                        .label(s::WT_NOT_NOW)
                        .on_click(|_, w, cx| w.close_dialog(cx)),
                    )
                    .child(
                        crate::ui::button::primary(
                            "push-signin-yes",
                            crate::ui::button::Size::Regular,
                        )
                        .label(s::TOK_SIGN_IN)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = weak.update(cx, |this, cx| this.open_sign_in(None, w, cx));
                        }),
                    ),
            )
        });
    }

    /// Push; `skip_hooks` (only from a failed pre-push hook's banner, confirmed) adds
    /// `--no-verify`. A failure with a pre-push hook installed gets the hook banner with Retry.
    pub(in crate::ui::tab) fn push_with(
        &mut self,
        force: bool,
        skip_hooks: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let has_upstream = self
            .repo
            .as_ref()
            .and_then(|s| s.status.as_ref())
            .is_some_and(|s| s.branch.upstream.is_some());
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let pushed_root = this.root();
            let failed_root = pushed_root.clone();
            this.run_long_full(
                s::PUSHING,
                window,
                cx,
                move |r, p| async move {
                    let (r, p) = (&r, &p);
                    {
                        r.push_branch_with(has_upstream, force, skip_hooks, p)
                            .await
                            .map_err(|e| error_text(&e))
                    }
                },
                move |this, w, cx| {
                    if this.root() == pushed_root {
                        this.offer_push_signin(w, cx);
                    }
                },
                move |this, e, w, cx| {
                    if this.root() == failed_root
                        && this.signin_after_failure(&e, After::Push { force }, w, cx)
                    {
                        return;
                    }
                    if e == s::ERR_BEHIND.get() {
                        // The server refused it, not a hook: the banner offers Pull.
                        this.op_error = Some(e);
                        cx.notify();
                        return;
                    }
                    if crate::git::lfs::is_locked_push_error(&e) {
                        // git-lfs's pre-push hook refused: skipping hooks would skip the upload.
                        this.op_error = Some(format!("{}\n\n{e}", s::LFS_PUSH_LOCKED));
                        cx.notify();
                        return;
                    }
                    this.report_hook_failure(
                        crate::git::hooks::HookedOp::Push,
                        e,
                        std::rc::Rc::new(move |this, skip, w, cx| {
                            this.push_with(force, skip, w, cx)
                        }),
                        cx,
                    )
                },
            );
        };
        if force {
            // The preview names the remote commits replaced and warns when the remote moved.
            self.confirm_with_preview(
                window,
                cx,
                crate::git::preview::Risky::ForcePush,
                (s::FORCE_PUSH_TITLE.get(), s::FORCE_PUSH.get()),
                s::FORCE_PUSH_DESC.to_string(),
                go,
            );
        } else {
            go(self, window, cx);
        }
    }

    pub(in crate::ui::tab) fn start_clone(
        &mut self,
        url: String,
        dest: PathBuf,
        opts: crate::git::large::CloneOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.progress.is_some() {
            return;
        }
        let p = self.start_progress(s::CLONING, cx);
        let (git, log) = (self.settings.git(), self.log.clone());
        self.busy = true;
        self.op_error = None;
        self.open_error = None;
        cx.spawn_in(window, async move |this, cx| {
            let target = dest.clone();
            let ask = CloneAsk {
                url: url.clone(),
                dest: dest.clone(),
                opts,
            };
            let result =
                async move { branch_ops::clone_with(&git, &url, &target, opts, &log, &p).await }
                    .await;
            let _ = this.update_in(cx, |this, w, cx| {
                this.busy = false;
                this.progress = None;
                this.activity_dropped();
                match result {
                    Ok(()) => this.open(dest, cx),
                    Err(e) => {
                        let text = error_text(&e);
                        let then = After::Clone(Box::new(ask));
                        this.signin_after_failure(&text, then, w, cx);
                        this.open_error = Some(text.clone());
                        this.op_error = Some(text);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Restarts the background fetch timer for the open repo (off when the interval is 0).
    pub(in crate::ui::tab) fn schedule_background_fetch(&mut self, cx: &mut Context<Self>) {
        let minutes = self.settings.background_fetch_minutes;
        if minutes == 0 {
            self._fetch_task = None;
            return;
        }
        let every = Duration::from_secs(u64::from(minutes) * 60);
        self._fetch_task = Some(cx.spawn(async move |this, cx| {
            // Soon after opening, then at each interval.
            let mut wait = FIRST_FETCH;
            let mut round = 0u32;
            loop {
                cx.background_executor().timer(wait).await;
                wait = every;
                let repo = this.update(cx, |this, cx| {
                    let front = this.is_in_front(cx);
                    let due = front || round.is_multiple_of(BEHIND_ROUNDS);
                    round = round.wrapping_add(1);
                    // Skip a round while the user's own command is running.
                    let free = !this.busy && this.progress.is_none();
                    this.repo
                        .as_ref()
                        .filter(|s| due && free && !s.remotes.is_empty())
                        .map(|s| s.repo.clone())
                });
                let Ok(repo) = repo else { break };
                let Some(repo) = repo else { continue };
                let result = async move {
                    let quiet = Progress::default();
                    repo.fetch_all(Mode::Background, &quiet).await
                }
                .await;
                // Never on screen: offline for a while, or a server that wants a sign-in, is for
                // the user's own next fetch to say. Tried again next time, less often when it is
                // not the network, as that rarely mends itself.
                if let Err(e) = &result {
                    tracing::info!("background fetch failed: {e}");
                    if !crate::git::problem::is_offline(&e.to_string()) {
                        wait = every.max(AFTER_REFUSAL);
                    }
                    continue;
                }
                let alive = this.update(cx, |this, cx| {
                    this.refresh_soon(cx);
                    this.refresh_remote_tags(cx);
                    // The network is back: the pull requests need not wait for their own turn.
                    if this.repo.as_ref().is_some_and(|s| s.github.offline) {
                        this.refresh_github(true, cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    /// Whether this tab is the one shown in its window.
    fn is_in_front(&self, cx: &App) -> bool {
        app_state::shells(cx)
            .into_iter()
            .filter_map(|(_, s)| s.upgrade())
            .any(|s| s.read(cx).shows(self.id))
    }
}
