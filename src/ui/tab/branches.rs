//! Branches, tags and remotes: the left panel with its menus, the toolbar's Fetch / Pull / Push /
//! Branch / Clone, text prompts, the progress banner for long commands and the background fetch.
//! Every write goes through `run_write` (or `run_long` for network commands), so the graph, refs
//! and status are read again after it.

use std::rc::Rc;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::PopupMenu;

use super::*;
use crate::git::branch_ops::{self, PullMode};
use crate::git::refs::{Ref, split_remote};
use crate::git::runner::Progress;
use crate::git::{GitError, Mode};
use crate::ui::button::Size;
use crate::ui::zoom::px;

/// The text shown for a failed git command: git's own stderr when there is one.
/// Unzoomed width a left panel section header spends besides its title: padding, chevron,
/// icon, gaps and one small button.
const SECTION_HEADER_CHROME: f32 = 120.;
/// How long "Pushed" and the like stay after the refresh that shows the result.
const DONE_SHOWN_MS: u64 = 2500;

/// What a long command's notice says once it has finished.
pub(super) fn done_label(running: &'static str) -> &'static str {
    match running {
        s::FETCHING => s::FETCHED,
        s::PULLING => s::PULLED,
        s::PUSHING => s::PUSHED,
        s::COMMITTING_AND_PUSHING => s::COMMITTED_AND_PUSHED,
        _ => s::DONE,
    }
}

pub(super) fn error_text(e: &GitError) -> String {
    match e {
        GitError::Failed { stderr, .. } if !stderr.is_empty() => {
            super::signin_dialog::refusal_text(stderr)
                .or_else(|| plain_error(stderr).map(str::to_string))
                .unwrap_or_else(|| stderr.clone())
        }
        GitError::Cancelled => s::CANCELLED.to_string(),
        GitError::Other(m) => plain_error(m).map_or_else(|| m.clone(), str::to_string),
        other => other.to_string(),
    }
}

/// git's failure in one plain sentence, when [`problem::classify`] recognises it; git's own text
/// stays in the command log.
pub(super) fn plain_error(stderr: &str) -> Option<&'static str> {
    use crate::git::problem::{self, Problem};
    Some(match problem::classify(stderr)? {
        Problem::NoRemote => s::ERR_NO_REMOTE,
        Problem::Behind => s::ERR_BEHIND,
        Problem::StaleLease => s::ERR_STALE_LEASE,
        Problem::SignIn => s::ERR_SIGN_IN,
        Problem::SshKey => s::ERR_SSH_KEY,
        Problem::NotFound => s::ERR_NOT_FOUND,
        Problem::Offline => s::ERR_OFFLINE,
        Problem::RemoteExists => s::ERR_REMOTE_EXISTS,
        Problem::NoCommits => s::ERR_NO_COMMITS,
        Problem::LocalChanges => s::ERR_LOCAL_CHANGES,
        Problem::Locked => s::ERR_LOCKED,
    })
}

type Menu = PopupMenu;
/// A window action shared by several buttons of one dialog.
type WindowAction = Rc<dyn Fn(&mut Window, &mut App)>;

fn offer_signin_after_push(github: bool, signed_out: bool, offered: bool) -> bool {
    github && signed_out && !offered
}

impl Tab {
    /// Pins `full_ref` to the graph's leftmost lane, or unpins it when it already is (D9); saved
    /// for this repository, and every tab showing it lays its graph out again.
    pub(super) fn toggle_pin_branch(&mut self, full_ref: String, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        let pin = (state.pinned_branch.as_deref() != Some(full_ref.as_str())).then_some(full_ref);
        state.pinned_branch = pin.clone();
        // Laid out again off the UI thread; the rows on screen stay until it is done.
        let tip = state.pinned_tip();
        let commits = state.commits.clone();
        cx.spawn(async move |this, cx| {
            let t2 = tip.clone();
            let laid = cx
                .background_spawn(async move { crate::app::repo_view::lay_out(&commits, t2) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.repo.as_mut()
                    && state.pinned_tip() == tip
                    && state.rows.len() == laid.1.len()
                {
                    state.take_layout(tip, laid);
                    cx.notify();
                }
            });
        })
        .detach();
        let root = state.repo.root.clone();
        crate::ui::app_state::update_settings(cx, |st| {
            st.update_repo(&root, |p| p.pinned_branch = pin)
        });
        self.refresh_soon(cx);
        cx.notify();
    }

    /// Runs a network command (fetch, pull, push, clone-like) with the progress banner and a
    /// Cancel button, then refreshes.
    pub(super) fn run_long<F: Future<Output = Result<(), GitError>> + Send + 'static>(
        &mut self,
        label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(Repo, Progress) -> F + Send + 'static,
    ) {
        self.run_long_then(label, window, cx, f, |_, _, _| {});
    }

    /// As `run_long`, with `on_ok` after a success.
    pub(super) fn run_long_then<F: Future<Output = Result<(), GitError>> + Send + 'static>(
        &mut self,
        label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(Repo, Progress) -> F + Send + 'static,
        on_ok: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.progress.is_some() {
            return; // One long command at a time.
        }
        let p = self.start_progress(label, cx);
        self.run_write(
            window,
            cx,
            move |r| async move { f(r, p).await.map_err(|e| error_text(&e)) },
            on_ok,
        );
    }

    /// As `run_long_then`, with `on_err` deciding how a failure is shown.
    pub(super) fn run_long_full<F: Future<Output = Result<(), String>> + Send + 'static>(
        &mut self,
        label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(Repo, Progress) -> F + Send + 'static,
        on_ok: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        on_err: impl FnOnce(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.progress.is_some() {
            return; // One long command at a time.
        }
        let p = self.start_progress(label, cx);
        self.run_write_full(
            window,
            cx,
            move |r| f(r, p),
            move |this, (), w, cx| on_ok(this, w, cx),
            on_err,
        );
    }

    /// Shows the progress banner and repaints it while the command runs.
    pub(super) fn start_progress(
        &mut self,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> Progress {
        let p = Progress::default();
        self.progress = Some((label, p.clone()));
        self._progress_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let alive = this.update(cx, |this, cx| {
                    cx.notify();
                    this.progress.is_some()
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        }));
        cx.notify();
        p
    }

    /// A dialog with one text input per field: (label, initial value). `on_ok` gets the values.
    pub(super) fn prompt(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        title: &'static str,
        fields: Vec<(&'static str, String)>,
        ok: &'static str,
        on_ok: impl Fn(&mut Self, Vec<String>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.prompt_checked(window, cx, (title, ok), fields, |_| None, on_ok);
    }

    /// [`Self::prompt`] whose OK button is disabled, saying why, while `check` (given the
    /// trimmed values) returns a reason.
    pub(super) fn prompt_checked(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        (title, ok): (&'static str, &'static str),
        fields: Vec<(&'static str, String)>,
        check: impl Fn(&[String]) -> Option<&'static str> + 'static,
        on_ok: impl Fn(&mut Self, Vec<String>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let inputs: Vec<(&'static str, Entity<InputState>)> = fields
            .into_iter()
            .map(|(label, init)| {
                let input = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(label)
                        .default_value(init)
                });
                (label, input)
            })
            .collect();
        let first = inputs.first().map(|(_, i)| i.read(cx).focus_handle(cx));
        let weak = cx.entity().downgrade();
        let values = inputs.clone();
        let checked = inputs.clone();
        crate::ui::modal::ask_checked(
            window,
            cx,
            crate::ui::modal::Ask {
                title: title.into(),
                ok: ok.into(),
                main: crate::ui::modal::Main::Primary,
            },
            move |_, _| {
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(inputs.iter().map(|(label, input)| {
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .w_full()
                            .child(div().text_xs().child(*label))
                            .child(Input::new(input).cleanable(true))
                    }))
                    .into_any_element()
            },
            first,
            move |cx| {
                let vals: Vec<String> = checked
                    .iter()
                    .map(|(_, i)| i.read(cx).value().trim().to_string())
                    .collect();
                check(&vals).map(SharedString::from)
            },
            move |window, cx| {
                let vals: Vec<String> = values
                    .iter()
                    .map(|(_, i)| i.read(cx).value().trim().to_string())
                    .collect();
                let _ = weak.update(cx, |this, cx| on_ok(this, vals, window, cx));
            },
        );
    }

    // Actions

    pub(super) fn create_branch_at(
        &mut self,
        at: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.ai_available(cx) {
            self.create_branch_with_ai(at, window, cx);
            return;
        }
        self.prompt(
            window,
            cx,
            s::CREATE_BRANCH_TITLE,
            vec![(s::BRANCH_NAME, String::new())],
            s::CREATE_BRANCH,
            move |this, v, window, cx| {
                let (name, at) = (v[0].clone(), at.clone());
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            r.create_branch(&name, &at, true)
                                .await
                                .map_err(|e| error_text(&e))
                        }
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    /// The create-branch dialog with "Suggest names" (D8: only when AI is available): what
    /// is typed in the name box is sent as the description, and Claude's valid names show as
    /// buttons that fill the box. Creating stays the dialog's own button.
    fn create_branch_with_ai(&mut self, at: String, window: &mut Window, cx: &mut Context<Self>) {
        use crate::ai::tasks::branch_name;
        let name_in = cx.new(|cx| InputState::new(window, cx).placeholder(s::BRANCH_NAME));
        let names: std::rc::Rc<std::cell::RefCell<Vec<String>>> = Default::default();
        let assist = {
            let (input, names) = (name_in.clone(), names.clone());
            super::ai_assist::Assist::new(move |ws, me, window, cx| {
                let description = input.read(cx).value().trim().to_string();
                if description.is_empty() {
                    ws.op_error = Some(s::AI_BRANCH_NEED_TEXT.into());
                    cx.notify();
                    return;
                }
                let names = names.clone();
                ws.assist_run(
                    me,
                    window,
                    cx,
                    move |repo| async move {
                        let repo = &repo;
                        let prefixes =
                            branch_name::prefixes(&branch_name::local_branches(repo).await);
                        let req = branch_name::request(&description, &prefixes);
                        Ok((
                            req,
                            super::ai_assist::Sends::Only(s::AI_BRANCH_SENDS),
                            repo.clone(),
                        ))
                    },
                    |v, repo| async move {
                        Ok(branch_name::valid(&repo, branch_name::parse(&v)?).await)
                    },
                    move |ws, list, cost, window, cx| {
                        if list.is_empty() {
                            ws.op_error = Some(s::AI_BRANCH_NONE.into());
                        }
                        *names.borrow_mut() = list;
                        ws.ai_cost_notice(cost, cx);
                        window.refresh();
                    },
                );
            })
        };
        self.field_dialog(
            window,
            cx,
            (s::CREATE_BRANCH_TITLE, s::BRANCH_NAME, s::CREATE_BRANCH),
            name_in,
            super::ai_assist::AiField {
                id: "branch-ai",
                label: s::AI_BRANCH_SUGGEST,
                tip: s::AI_BRANCH_TIP,
                assist,
                choices: Some(names),
            },
            move |this, name, window, cx| {
                let at = at.clone();
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            r.create_branch(&name, &at, true)
                                .await
                                .map_err(|e| error_text(&e))
                        }
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    pub(super) fn create_tag_at(
        &mut self,
        at: String,
        annotated: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The version after the newest one, in the repository's own style, to keep or change.
        let next = self.repo.as_ref().and_then(|st| {
            let tags = st.refs.iter().filter(|r| r.kind == RefKind::Tag);
            crate::app::version_order::next(&tags.map(|r| r.name.as_str()).collect::<Vec<_>>())
        });
        let mut fields = vec![(s::TAG_NAME, next.unwrap_or_default())];
        if annotated {
            fields.push((s::TAG_MESSAGE, String::new()));
        }
        self.prompt(
            window,
            cx,
            if annotated {
                s::CREATE_ANNOTATED_TAG_TITLE
            } else {
                s::CREATE_TAG_TITLE
            },
            fields,
            s::CREATE_TAG,
            move |this, v, window, cx| {
                let name = v[0].clone();
                let message = v.get(1).cloned().filter(|m| !m.is_empty());
                let at = at.clone();
                if annotated && message.is_none() {
                    this.op_error = Some(s::NEED_TAG_MESSAGE.into());
                    cx.notify();
                    return;
                }
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            r.create_tag(&name, &at, message.as_deref())
                                .await
                                .map_err(|e| error_text(&e))
                        }
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    fn remotes(&self) -> Vec<String> {
        self.repo
            .as_ref()
            .map(|s| s.remotes.clone())
            .unwrap_or_default()
    }

    // Rendering

    /// Fetch, Pull (with its mode menu), Push (force-with-lease only from its menu), Branch.
    pub(super) fn render_remote_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.busy || self.progress.is_some();
        let mode = self.settings.pull_mode;
        let bare = self.repo.as_ref().is_some_and(|s| s.repo.bare);
        // A button shows its arrow and count only when there is something to pull or push
        // (maintainer, 2026-12-21, replacing 2026-12-18's "0 included"); with no upstream there
        // is nothing to count against.
        let counts = self
            .repo
            .as_ref()
            .and_then(|s| s.status.as_ref())
            .filter(|st| st.branch.upstream.is_some())
            .map(|st| (st.branch.ahead, st.branch.behind));
        let weak = cx.entity().downgrade();
        let weak2 = weak.clone();
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                self.tool("fetch", crate::ui::icons::FETCH, s::FETCH)
                    .tooltip(s::FETCH_TIP)
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, w, cx| this.fetch(w, cx))),
            )
            .child(
                self.tool("pull-main", crate::ui::icons::PULL, s::PULL)
                    .count(
                        counts
                            .filter(|(_, behind)| *behind > 0)
                            .map(|(_, behind)| format!("↓{behind}")),
                    )
                    .tooltip(s::PULL_TIP)
                    .menu_tip(s::PULL_OPTIONS)
                    .on_click(cx.listener(move |this, _, w, cx| this.pull(mode, w, cx)))
                    .disabled(busy || bare)
                    .menu(crate::ui::menus::full(move |menu: Menu, _, _| {
                        let mut menu = menu;
                        for (m, label) in [
                            (PullMode::FfIfPossible, s::PULL_FF),
                            (PullMode::FfOnly, s::PULL_FF_ONLY),
                            (PullMode::Rebase, s::PULL_REBASE),
                        ] {
                            let weak = weak.clone();
                            menu = menu.item(
                                crate::ui::menus::item(label).checked(m == mode).on_click(
                                    move |_, window, cx| {
                                        let _ =
                                            weak.update(cx, |this, cx| this.pull(m, window, cx));
                                    },
                                ),
                            );
                        }
                        menu
                    })),
            )
            .child(
                self.tool("push-main", crate::ui::icons::PUSH, s::PUSH)
                    .tooltip(s::PUSH_TIP)
                    .count(
                        counts
                            .filter(|(ahead, _)| *ahead > 0)
                            .map(|(ahead, _)| format!("↑{ahead}")),
                    )
                    .menu_tip(s::PUSH_OPTIONS)
                    .on_click(cx.listener(|this, _, w, cx| this.push(false, w, cx)))
                    .disabled(busy)
                    .menu(crate::ui::menus::full(move |menu: Menu, _, _| {
                        let (a, b) = (weak2.clone(), weak2.clone());
                        menu.item(
                            crate::ui::menus::item(s::PUSH).on_click(move |_, window, cx| {
                                let _ = a.update(cx, |this, cx| this.push(false, window, cx));
                            }),
                        )
                        .item(
                            crate::ui::menus::item(s::FORCE_PUSH_MENU).on_click(
                                move |_, window, cx| {
                                    let _ = b.update(cx, |this, cx| this.push(true, window, cx));
                                },
                            ),
                        )
                    })),
            )
            .child(crate::ui::toolbar::separator(cx))
            .child(
                self.tool("branch", crate::ui::icons::NEW_BRANCH, s::BRANCH)
                    .disabled(busy)
                    .on_click(
                        cx.listener(|this, _, w, cx| this.create_branch_at("HEAD".into(), w, cx)),
                    ),
            )
    }

    /// Clears the finished notice a moment after the refresh that shows its result.
    pub(super) fn clear_done_later(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(DONE_SHOWN_MS))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.progress_done = None;
                cx.notify();
            });
        })
        .detach();
    }

    /// Whether the graph, and so its bar, is what the centre shows.
    pub(super) fn graph_on_screen(&self) -> bool {
        self.editor.is_none()
            && self.rebase.is_none()
            && self.conflict.is_none()
            && self.explore.is_none()
            && self.diff_open.is_none()
            && self.pr_view.is_none()
            && self.issue_view.is_none()
    }

    /// The running command's name, git's last progress line and Cancel, then what it finished.
    fn progress_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        let theme = cx.theme().clone();
        let row = div().flex().items_center().gap_2().min_w_0();
        Some(if let Some((label, p)) = self.progress.as_ref() {
            let p = p.clone();
            row.child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(*label),
            )
            .child(
                div()
                    .min_w_0()
                    .max_w(px(crate::ui::layout::TOAST_LINE_W))
                    .truncate()
                    .text_color(theme.muted_foreground)
                    .child(p.line()),
            )
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::secondary("cancel-op", crate::ui::button::Size::Small)
                    .label(s::CANCEL)
                    .on_click(move |_, _, _| p.cancel()),
                true,
            ))
        } else {
            row.child(crate::ui::icons::inline(crate::ui::icons::DONE).text_color(theme.success))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.progress_done?),
                )
        })
    }

    /// The progress at the right of the graph's bar (maintainer, 2026-12-18: in the bar above
    /// the graph, not floating over the column headers).
    pub(super) fn render_progress_inline(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(
            self.progress_row(cx)?
                .id("progress-inline")
                .ml_auto()
                .flex_shrink(1.)
                .text_xs()
                .into_any_element(),
        )
    }

    /// The same, floating over the top of the panes while something other than the graph fills
    /// the centre (a diff, the editor), so nothing under it moves when it comes and goes.
    pub(super) fn render_progress_toast(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.graph_on_screen() {
            return None;
        }
        let theme = cx.theme().clone();
        let content = self.progress_row(cx)?;
        Some(
            div()
                .absolute()
                .top(px(crate::ui::layout::TOAST_INSET))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("progress-toast")
                        .occlude()
                        .max_w(px(crate::ui::layout::TOAST_MAX_W))
                        .bg(theme.popover)
                        .border_1()
                        .border_color(theme.border)
                        .rounded(theme.radius)
                        .shadow_md()
                        .overflow_hidden()
                        .child(content.px_3().py_2()),
                )
                .into_any_element(),
        )
    }

    /// The last error, in the flow above the panes (it stays until dismissed).
    pub(super) fn render_banners(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div().flex_none().when_some(
            self.op_error
                .clone()
                .filter(|e| super::history::shows_as_error(e)),
            |d, e| {
                d.child(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Danger, cx)
                        .items_start()
                        .child(
                            div()
                                .id("op-error")
                                .flex_1()
                                .min_w_0()
                                .max_h(px(110.))
                                .overflow_y_scrollbar()
                                .child(e),
                        )
                        .when(self.ai_available(cx), |d| {
                            d.child(crate::ui::toolbar::pointer(
                                crate::ui::button::secondary(
                                    "explain-error",
                                    crate::ui::button::Size::Small,
                                )
                                .icon(crate::ui::icons::AI)
                                .label(s::AI_EXPLAIN)
                                .tooltip(s::AI_EXPLAIN_TIP)
                                .disabled(self.busy)
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.ai_explain_error(w, cx)),
                                ),
                                !self.busy,
                            ))
                        })
                        .child(crate::ui::toolbar::pointer(
                            crate::ui::button::secondary(
                                "dismiss-error",
                                crate::ui::button::Size::Small,
                            )
                            .icon(crate::ui::icons::CLOSE)
                            .label(s::DISMISS)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.op_error = None;
                                cx.notify();
                            })),
                            true,
                        )),
                )
            },
        )
    }
}

/// The right-click menu for one ref, shared by the left panel and the graph's labels.
pub(super) fn ref_menu(
    weak: WeakEntity<Tab>,
    r: Ref,
) -> impl Fn(Menu, &mut Window, &mut Context<Menu>) -> Menu + 'static {
    move |menu: Menu, window, cx| {
        let github = weak
            .upgrade()
            .and_then(|w| w.read(cx).repo.as_ref().and_then(|s| s.github_repo.clone()));
        // Start a change request only where the forge has them (never for plain git).
        let can_cr = weak
            .upgrade()
            .is_some_and(|w| w.read(cx).forge_capabilities().change_requests);
        let soloing = weak.upgrade().is_some_and(|w| {
            w.read(cx)
                .repo
                .as_ref()
                .is_some_and(|s| !s.walk.only.is_empty())
        });

        let item = |label: &'static str,
                    arg: String,
                    f: fn(&mut Tab, String, &mut Window, &mut Context<Tab>)| {
            let weak = weak.clone();
            crate::ui::menus::item(label).on_click(move |_, window, cx| {
                let _ = weak.update(cx, |this, cx| f(this, arg.clone(), window, cx));
            })
        };
        let copy = |label: &'static str, text: String| {
            crate::ui::menus::item(label).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
            })
        };
        let pin_item = crate::app::repo_view::full_branch_ref(&r).map(|full| {
            let pinned = weak.upgrade().is_some_and(|w| {
                w.read(cx)
                    .repo
                    .as_ref()
                    .is_some_and(|s| s.pinned_branch.as_deref() == Some(full.as_str()))
            });
            let weak = weak.clone();
            crate::ui::menus::item(if pinned { s::UNPIN } else { s::PIN_TO_LEFT }).on_click(
                move |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.toggle_pin_branch(full.clone(), cx));
                },
            )
        });
        let menu = match pin_item {
            Some(i) => menu.item(i).separator(),
            None => menu,
        };
        let n = r.name.clone();
        let in_stack = weak
            .upgrade()
            .is_some_and(|w| w.read(cx).stack_of(&r.name).is_some());
        // A branch checked out in another worktree: open that worktree (here, a tab, a window).
        let held = weak.upgrade().and_then(|w| {
            w.read(cx)
                .repo
                .as_ref()
                .and_then(|s| s.held_elsewhere(&r.name))
                .map(|w| w.path.clone())
        });
        let menu = match (r.kind == RefKind::Branch, held) {
            (true, Some(path)) => {
                use super::tools::Target;
                let open = |label: &'static str, target: Target| {
                    let (weak, path) = (weak.clone(), path.clone());
                    crate::ui::menus::item(label).on_click(move |_, window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.open_worktree(path.clone(), target, window, cx)
                        });
                    })
                };
                menu.item(open(s::WT_OPEN_ITS, Target::Here))
                    .item(open(s::WT_OPEN_ITS_TAB, Target::NewTab))
                    .item(open(s::WT_OPEN_ITS_WINDOW, Target::NewWindow))
                    .separator()
            }
            _ => menu,
        };
        // Every item has an icon; related actions sit in submenus (maintainer, 2026-12-16).
        let rebase_sub = |n: String| {
            let weak = weak.clone();
            move |m: Menu, _: &mut Window, _: &mut Context<Menu>| {
                let item =
                    |label: &'static str,
                     f: fn(&mut Tab, String, &mut Window, &mut Context<Tab>)| {
                        let (weak, n) = (weak.clone(), n.clone());
                        crate::ui::menus::item(label).on_click(move |_, window, cx| {
                            let _ = weak.update(cx, |this, cx| f(this, n.clone(), window, cx));
                        })
                    };
                m.item(item(s::REBASE_CURRENT_ONTO, Tab::rebase_onto))
                    .item(item(
                        s::REBASE_ONTO_INTERACTIVE,
                        Tab::rebase_onto_interactive,
                    ))
            }
        };
        // Only while the current branch can move straight forward: no greyed item otherwise.
        let catch_up = |m: Menu| {
            let Some((label, full)) = weak.upgrade().and_then(|w| {
                let st = w.read(cx).repo.as_ref()?;
                let to = st.catch_up_target(&r)?;
                let current = st.refs.iter().find(|x| x.is_head)?;
                let full = crate::app::repo_view::full_branch_ref(to)?;
                Some((s::catch_up(&current.name, &to.name), full))
            }) else {
                return m;
            };
            let weak = weak.clone();
            m.item(
                crate::ui::menus::item(label).on_click(move |_, window, cx| {
                    let _ = weak.update(cx, |t, cx| t.fast_forward(full.clone(), window, cx));
                }),
            )
        };
        let built = match r.kind {
            RefKind::Branch => {
                let m = menu
                    .item(item(s::CHECKOUT, n.clone(), Tab::checkout_local).disabled(r.is_head))
                    .item(item(
                        s::CREATE_BRANCH_HERE,
                        n.clone(),
                        Tab::create_branch_at,
                    ))
                    .map(catch_up)
                    .item(
                        item(s::MERGE_INTO_CURRENT, n.clone(), Tab::merge_branch)
                            .disabled(r.is_head),
                    );
                let m = if r.is_head {
                    m.item(crate::ui::menus::item(s::REBASE_SUBMENU).disabled(true))
                } else {
                    crate::ui::menus::sub(m, s::REBASE_SUBMENU, window, cx, rebase_sub(n.clone()))
                };
                let m = m
                    .item(super::github::start_pr_item(&weak, &n, can_cr))
                    .separator();
                let (w, tn) = (weak.clone(), n.clone());
                let m = crate::ui::menus::sub(m, s::TAG_SUBMENU, window, cx, move |m, _, _| {
                    let item = |label: &'static str, annotated: bool| {
                        let (w, tn) = (w.clone(), tn.clone());
                        crate::ui::menus::item(label).on_click(move |_, window, cx| {
                            let _ = w.update(cx, |t, cx| {
                                t.create_tag_at(tn.clone(), annotated, window, cx)
                            });
                        })
                    };
                    m.item(item(s::CREATE_TAG_HERE, false))
                        .item(item(s::CREATE_ANNOTATED_TAG_HERE, true))
                });
                let m = m
                    .item(item(s::WT_CREATE, n.clone(), |t, n, w, c| {
                        t.create_worktree(n.clone(), Some(n), w, c)
                    }))
                    .item(item(s::SET_UPSTREAM_MENU, n.clone(), Tab::set_upstream))
                    .item(item(s::RENAME_MENU, n.clone(), Tab::rename_branch))
                    .item(
                        item(s::DELETE_BRANCH_MENU, n.clone(), Tab::delete_branch)
                            .disabled(r.is_head),
                    )
                    .separator()
                    .map(|m| super::stacks::stack_items(m, &weak, &n, in_stack, can_cr))
                    .separator();
                let (name, link) = (
                    n.clone(),
                    github
                        .as_ref()
                        .map(|g| crate::git::history::github_branch_url(g, &n)),
                );
                crate::ui::menus::sub(m, s::COPY_SUBMENU, window, cx, move |m, _, _| {
                    m.item(copy(s::COPY_BRANCH_NAME, name.clone()))
                        .item(match &link {
                            Some(l) => copy(s::COPY_BRANCH_LINK, l.clone()),
                            None => crate::ui::menus::item(s::COPY_BRANCH_LINK).disabled(true),
                        })
                })
            }
            RefKind::Remote => {
                let m = menu
                    .item(item(s::CHECKOUT_TRACKING, n.clone(), Tab::checkout_remote))
                    .item(item(
                        s::CREATE_BRANCH_HERE,
                        n.clone(),
                        Tab::create_branch_at,
                    ))
                    .map(catch_up)
                    .item(item(s::MERGE_INTO_CURRENT, n.clone(), Tab::merge_branch));
                crate::ui::menus::sub(m, s::REBASE_SUBMENU, window, cx, rebase_sub(n.clone()))
                    .item(super::github::start_pr_item(&weak, &n, can_cr))
                    .separator()
                    .item(item(
                        s::DELETE_REMOTE_BRANCH_MENU,
                        n.clone(),
                        Tab::delete_remote_branch,
                    ))
                    .separator()
                    .item(copy(s::COPY_BRANCH_NAME, n))
            }
            RefKind::Tag => menu
                .item(item(
                    s::CHECKOUT_DETACHED,
                    r.target.clone(),
                    Tab::checkout_commit,
                ))
                .item(item(
                    s::CREATE_BRANCH_HERE,
                    r.target.clone(),
                    Tab::create_branch_at,
                ))
                .separator()
                .item(item(s::PUSH_TAG, n.clone(), Tab::push_tag))
                .item(item(s::DELETE_TAG_MENU, n.clone(), Tab::delete_tag))
                .separator()
                .item(copy(s::COPY_TAG_NAME, n)),
            RefKind::Stash => menu
                .item(item(s::STASH_APPLY, n.clone(), Tab::stash_apply))
                .item(item(s::STASH_POP, n.clone(), Tab::stash_pop))
                .item(item(s::STASH_VIEW, n.clone(), Tab::view_stash))
                .separator()
                .item(item(s::STASH_DROP, n.clone(), Tab::stash_drop))
                .separator()
                .item(copy(s::COPY_STASH_NAME, n)),
        };
        super::explore::ref_explore_items(built, &weak, &r, soloing, window, cx)
    }
}

/// The diverged-checkout dialog's text, in plain words with the right plurals:
/// "main has 1 commit that isn't on origin/main. origin/main has 2 commits you don't have.
/// Resetting keeps a backup of your commits in the Timeline."
fn remote_checkout_desc(local: &str, remote: &str, ahead: usize, behind: usize) -> String {
    let mine = if ahead == 1 {
        format!("{local} has 1 {} {remote}.", s::REMOTE_CHECKOUT_ONE)
    } else {
        format!("{local} has {ahead} {} {remote}.", s::REMOTE_CHECKOUT_MANY)
    };
    let theirs = match behind {
        0 => String::new(),
        1 => format!(" {remote} {}", s::REMOTE_CHECKOUT_THEIRS_ONE),
        n => format!(" {remote} has {n} {}", s::REMOTE_CHECKOUT_THEIRS_MANY),
    };
    format!("{mine}{theirs} {}", s::REMOTE_CHECKOUT_RESET_NOTE)
}

#[cfg(test)]
mod remote_checkout_desc_tests {
    use super::remote_checkout_desc;

    #[test]
    fn plain_words_and_plurals() {
        assert_eq!(
            remote_checkout_desc("main", "origin/main", 1, 0),
            "main has 1 commit that isn't on origin/main. Resetting keeps a backup of your commits in the Timeline."
        );
        assert_eq!(
            remote_checkout_desc("main", "origin/main", 3, 2),
            "main has 3 commits that aren't on origin/main. origin/main has 2 commits you don't have. Resetting keeps a backup of your commits in the Timeline."
        );
        assert!(
            remote_checkout_desc("main", "origin/main", 2, 1)
                .contains("has 1 commit you don't have.")
        );
    }
}

/// One row of the left panel's virtual list (`Tab::side_items`). Equal items have equal heights,
/// which is all the list keeps between frames.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum SideItem {
    /// The fold button.
    Top,
    /// A section header: `local`, `remote` or `tags`.
    Header(&'static str),
    /// A name folder (`key` is `section:path`), at `depth` levels in.
    Folder {
        key: String,
        name: String,
        count: usize,
        depth: usize,
    },
    /// A remote's name above its branches.
    RemoteHead(String),
    /// A local branch: `at` in the repository's refs, `ix` among the local branches.
    Branch {
        at: usize,
        ix: usize,
        label: String,
        depth: usize,
    },
    /// A remote branch: `at` in the repository's refs, `ix` among the remote branches.
    Remote {
        at: usize,
        ix: usize,
        label: String,
        depth: usize,
    },
    /// A tag: `at` in the repository's refs, `ix` among the tags.
    Tag {
        at: usize,
        ix: usize,
        label: String,
        depth: usize,
    },
    /// A section built whole as one item: one of the `TAIL_*` numbers.
    Tail(u8),
}

pub(super) const TAIL_STASHES: u8 = 0;
pub(super) const TAIL_WORKTREES: u8 = 1;
pub(super) const TAIL_ISSUES: u8 = 2;
pub(super) const TAIL_PRS: u8 = 3;
pub(super) const TAIL_ACTIONS: u8 = 4;
pub(super) const TAIL_HOOKS: u8 = 5;

/// Tells the list which items changed between `old` and `new`: the run between their common
/// start and end is spliced, so the scroll position holds when rows above it do not change.
/// The whole-section items are always measured again, as their contents change without their item.
pub(super) fn sync_list(state: &ListState, old: &[SideItem], new: &[SideItem]) {
    let (from, old_end, new_end) = changed_run(old, new);
    if from < old_end || from < new_end {
        state.splice(from..old_end, new_end - from);
    }
    for (ix, item) in new.iter().enumerate() {
        if matches!(item, SideItem::Tail(_)) {
            state.remeasure_items(ix..ix + 1);
        }
    }
}

/// The run of `old` (`from..old_end`) that becomes `new[from..new_end]`, the rest being equal.
fn changed_run<T: PartialEq>(old: &[T], new: &[T]) -> (usize, usize, usize) {
    let from = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[from..]
        .iter()
        .rev()
        .zip(new[from..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (from, old.len() - tail, new.len() - tail)
}

#[cfg(test)]
mod side_list_tests {
    use super::changed_run;

    #[test]
    fn only_the_changed_run_is_replaced() {
        assert_eq!(changed_run(&[1, 2, 3], &[1, 2, 3]), (3, 3, 3));
        assert_eq!(changed_run(&[1, 2, 3, 4], &[1, 9, 9, 4]), (1, 3, 3));
        assert_eq!(changed_run(&[1, 2, 3], &[1, 2, 7, 8, 3]), (2, 2, 4));
        assert_eq!(changed_run(&[1, 2, 3, 4], &[1, 4]), (1, 3, 1));
        assert_eq!(changed_run::<u8>(&[], &[5, 6]), (0, 0, 2));
        assert_eq!(changed_run(&[5, 6], &[]), (0, 2, 0));
        // A repeated value at the join is not counted twice.
        assert_eq!(changed_run(&[1, 1], &[1]), (1, 2, 1));
    }
}

mod checkout;
mod remote_ops;
mod sidebar;
#[cfg(test)]
mod tests;
