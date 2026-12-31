//! The questions before a commit (maintainer, 2026-12-31): files that look like a mistake
//! (`git::risky`), and a commit straight to the branch everyone's work starts from. Each is asked
//! once for a commit and can be overruled; a clean commit is never held up by a dialog.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::checkbox::Checkbox;

use super::branches::error_text;
use super::*;
use crate::git::risky::{self, Found};
use crate::ui::button::{self, Size};
use crate::ui::zoom::px;

/// The most files the question lists.
const LISTED: usize = 8;

/// The commit that was asked for.
#[derive(Clone, Copy)]
pub(super) struct Want {
    pub stage_all: bool,
    pub push: bool,
    pub skip_hooks: Option<bool>,
}

/// What has been asked about it already.
#[derive(Clone, Copy, Default)]
pub(super) struct Asked {
    pub files: bool,
    pub branch: bool,
    /// The answer was a new branch, made since the status was read.
    pub new_branch: bool,
}

/// One button of these questions: closes the dialog, then does `f` in the tab.
fn answer(
    b: gpui_kit::component::button::Button,
    label: impl Into<SharedString>,
    weak: &WeakEntity<Tab>,
    f: impl Fn(&mut Tab, &mut Window, &mut Context<Tab>) + 'static,
) -> gpui_kit::component::button::Button {
    let weak = weak.clone();
    b.label(label).on_click(move |_, w, cx| {
        w.close_dialog(cx);
        let _ = weak.update(cx, |this, cx| f(this, w, cx));
    })
}

fn cancel() -> gpui_kit::component::button::Button {
    button::secondary("pre-cancel", Size::Regular)
        .label(s::CANCEL)
        .on_click(|_, w, cx| w.close_dialog(cx))
}

impl Tab {
    /// Whether the commit can go ahead now. When not, a check has started that asks and then
    /// commits, or has nothing to ask and commits.
    pub(super) fn ready_to_commit(
        &mut self,
        want: Want,
        asked: Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !asked.files {
            self.check_files(want, asked, window, cx);
            return false;
        }
        if !asked.branch && self.main_branch_here(cx).is_some() {
            self.ask_main_branch(want, asked, window, cx);
            return false;
        }
        true
    }

    /// The branch checked out, when it is the one everyone's work starts from (the repository's
    /// default, `main` or `master`) and there is a server others take it from.
    fn main_branch_here(&self, cx: &App) -> Option<String> {
        let state = self.repo.as_ref()?;
        let status = state.status.as_ref()?;
        let branch = status.branch.head.clone()?;
        // The first commit has to go somewhere, and a merge or a rebase under way is finished
        // where it was started.
        let begun = status.branch.oid.is_some() && state.in_progress.is_none();
        let main = ["main", "master"].contains(&branch.as_str())
            || state.github.default_branch.as_deref() == Some(branch.as_str());
        let ok = app_state::settings(cx)
            .repo(&state.repo.root)
            .main_commits_ok;
        (begun && main && !ok && !state.remotes.is_empty()).then_some(branch)
    }

    fn check_files(
        &mut self,
        want: Want,
        asked: Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((repo, files)) = self
            .repo
            .as_ref()
            .and_then(|s| Some((s.repo.clone(), s.status.as_ref()?.files.clone())))
        else {
            return;
        };
        let (all, unborn) = (want.stage_all, self.unborn());
        let root = repo.root.clone();
        cx.spawn_in(window, async move |this, cx| {
            let looked = cx
                .background_spawn(async move { risky::look(&root, &files, all) })
                .await;
            let mut found = repo.without_lfs(looked).await;
            // Never a reason to stop a commit: without an answer there is nothing to warn about.
            // Before the first commit there is no HEAD to compare every change with.
            let tokens = repo.added_tokens(all && !unborn).await.unwrap_or_default();
            for t in tokens {
                if !found.iter().any(|f| f.path == t.path) {
                    found.push(t);
                }
            }
            let _ = this.update_in(cx, |this, window, cx| {
                if this.root() != Some(repo.root.clone()) {
                    return;
                }
                if found.is_empty() {
                    let asked = Asked {
                        files: true,
                        ..asked
                    };
                    this.commit_asked(want, asked, window, cx);
                } else {
                    this.ask_risky(found, want, asked, window, cx);
                }
            });
        })
        .detach();
    }

    fn unborn(&self) -> bool {
        let status = self.repo.as_ref().and_then(|s| s.status.as_ref());
        status.is_none_or(|s| s.branch.oid.is_none())
    }

    fn ask_risky(
        &mut self,
        found: Vec<Found>,
        want: Want,
        asked: Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        let asked = Asked {
            files: true,
            ..asked
        };
        let can_ignore = found.iter().any(|f| f.ignore().is_some());
        let main = cx.focus_handle();
        let focus = main.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let rows = found.iter().take(LISTED).enumerate().map(|(i, f)| {
                div()
                    .flex()
                    .flex_col()
                    .child(
                        crate::ui::labels::clip(("risky", i), f.path.clone())
                            .font_family(theme.mono_font_family.clone())
                            .text_sm(),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(s::risk(f.risk)),
                    )
            });
            let more = found.len().saturating_sub(LISTED);
            let body = div()
                .flex()
                .flex_col()
                .gap_2()
                .child(div().text_sm().child(s::RISKY_BODY))
                .children(rows)
                .when(more > 0, |d| {
                    d.child(
                        div()
                            .text_sm()
                            .child(crate::msg!("risky-more", count = more)),
                    )
                });
            let anyway = answer(
                button::secondary("risky-anyway", Size::Regular)
                    .when(!can_ignore, |b| b.track_focus(&main)),
                s::RISKY_ANYWAY,
                &weak,
                move |this, w, cx| this.commit_asked(want, asked, w, cx),
            );
            let mut footer = crate::ui::pattern::dialog_footer()
                .child(cancel())
                .child(anyway);
            if can_ignore {
                let found = found.clone();
                footer = footer.child(answer(
                    button::primary("risky-ignore", Size::Regular).track_focus(&main),
                    s::RISKY_IGNORE,
                    &weak,
                    move |this, w, cx| this.ignore_risky(&found, want, asked, w, cx),
                ));
            }
            dialog
                .title(s::RISKY_TITLE)
                .w(px(520.))
                .child(body)
                .footer(footer)
        });
        window.focus(&focus, cx);
    }

    /// Adds what can be ignored to `.gitignore`, takes it out of the staged files, and commits the
    /// rest, asking again about any that are left.
    fn ignore_risky(
        &mut self,
        found: &[Found],
        want: Want,
        asked: Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(status) = self.repo.as_ref().and_then(|s| s.status.clone()) else {
            return;
        };
        let ignored: Vec<Found> = (found.iter().filter(|f| f.ignore().is_some()))
            .cloned()
            .collect();
        let covers = |f: &Found, path: &str| match f.path.ends_with('/') {
            true => path.starts_with(&f.path),
            false => path == f.path,
        };
        let out = |path: &str| ignored.iter().any(|f| covers(f, path));
        let staged: Vec<String> = (status.staged().map(|f| f.path.clone()))
            .filter(|p| out(p))
            .collect();
        let rest = match want.stage_all {
            true => status.files.iter().any(|f| !out(&f.path)),
            false => status.staged().any(|f| !out(&f.path)),
        };
        let left = found.len() > ignored.len();
        let amend = self.commit_box.amend;
        self.doing(s::IGNORING, "");
        self.run_write(
            window,
            cx,
            move |r| async move {
                for line in ignored.iter().filter_map(Found::ignore) {
                    r.add_to_gitignore(&line).map_err(|e| e.to_string())?;
                }
                if !staged.is_empty() {
                    r.unstage(&staged).await.map_err(|e| error_text(&e))?;
                }
                Ok(())
            },
            move |this, window, cx| {
                if !rest && !amend {
                    this.op_notice = Some(s::RISKY_IGNORED_ALL.into());
                    cx.notify();
                    return;
                }
                let asked = Asked {
                    files: !left,
                    ..asked
                };
                this.commit_when_read(want, asked, window, cx);
            },
        );
    }

    /// Commits once the refresh that follows a write has read the status again.
    fn commit_when_read(
        &mut self,
        want: Want,
        asked: Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let status = repo.status().await;
            let _ = this.update_in(cx, |this, window, cx| {
                match status {
                    Ok(status) => {
                        if let Some(state) = this.repo.as_mut().filter(|s| s.repo.root == repo.root)
                        {
                            state.status = Some(status);
                            this.commit_asked(want, asked, window, cx);
                        }
                    }
                    Err(e) => this.op_error = Some(error_text(&e)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ask_main_branch(
        &mut self,
        want: Want,
        asked: Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(branch), Some(root)) = (self.main_branch_here(cx), self.root()) else {
            return;
        };
        let weak = cx.entity().downgrade();
        let quiet = Rc::new(Cell::new(false));
        let main = cx.focus_handle();
        let focus = main.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let (tick, told, root) = (quiet.clone(), quiet.clone(), root.clone());
            let here = answer(
                button::secondary("main-here", Size::Regular),
                crate::msg!("main-commit-here", branch = branch.clone()),
                &weak,
                move |this, w, cx| {
                    if told.get() {
                        app_state::update_settings(cx, |s| {
                            s.update_repo(&root, |p| p.main_commits_ok = true)
                        });
                    }
                    let asked = Asked {
                        branch: true,
                        ..asked
                    };
                    this.commit_asked(want, asked, w, cx);
                },
            );
            let new = answer(
                button::primary("main-new-branch", Size::Regular).track_focus(&main),
                s::MAIN_NEW_BRANCH,
                &weak,
                move |this, w, cx| this.commit_on_new_branch(want, asked, w, cx),
            );
            let body = div()
                .flex()
                .flex_col()
                .gap_3()
                .child(div().text_sm().child(s::MAIN_BODY))
                .child(
                    Checkbox::new("main-dont-ask")
                        .label(s::MAIN_DONT_ASK)
                        .checked(quiet.get())
                        .on_click(move |on: &bool, w, _| {
                            tick.set(*on);
                            w.refresh();
                        }),
                );
            dialog
                .title(crate::msg!("main-commit-title", branch = branch.clone()))
                .w(px(520.))
                .child(body)
                .footer(
                    crate::ui::pattern::dialog_footer()
                        .child(cancel())
                        .child(here)
                        .child(new),
                )
        });
        window.focus(&focus, cx);
    }

    /// Asks for the branch's name, makes it here with every change carried over, and commits.
    fn commit_on_new_branch(
        &mut self,
        want: Want,
        asked: Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prompt(
            window,
            cx,
            s::MAIN_BRANCH_TITLE.get(),
            vec![(s::MAIN_BRANCH_NAME.get(), String::new())],
            s::MAIN_BRANCH_OK.get(),
            move |this, v, window, cx| {
                let name = v[0].clone();
                this.doing(s::CREATING_BRANCH, &name);
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        r.create_branch(&name, "HEAD", true)
                            .await
                            .map_err(|e| error_text(&e))
                    },
                    move |this, window, cx| {
                        let asked = Asked {
                            branch: true,
                            new_branch: true,
                            ..asked
                        };
                        this.commit_when_read(want, asked, window, cx);
                    },
                );
            },
        );
    }
}
