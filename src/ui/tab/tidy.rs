//! Tidying up after a merge (maintainer, 2026-12-31): a line above the graph once a branch's pull
//! request is merged, a question that lists what will go, and `git::tidy` to do it. Never by
//! itself, and never when work would be lost.

use std::sync::Arc;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::ButtonVariant;

use super::branches::error_text;
use super::*;
use crate::git::tidy::{Merged, Plan, Stop, Tidied};
use crate::git::worktree::same_path;
use crate::ui::button::{self, Size};

/// How many "Not now" answers are remembered for one repository.
const REMEMBERED: usize = 50;

/// What tidying up will do, one thing on each line.
fn steps(plan: &Plan) -> String {
    let Merged {
        number,
        branch,
        base,
        ..
    } = plan.merged.clone();
    let merged = crate::msg!("tidy-merged", number, base = base.clone());
    let mut lines = vec![match plan.switch {
        true => crate::msg!("tidy-do-switch", base),
        false => crate::msg!("tidy-do-update", base),
    }];
    // Its name, as the left panel shows it: a whole path hides the rest of the list.
    if let Some(folder) = plan.worktree.as_ref().and_then(|p| p.file_name()) {
        lines.push(crate::msg!(
            "tidy-do-folder",
            folder = folder.to_string_lossy()
        ));
    }
    lines.push(match &plan.remote {
        Some(copy) => crate::msg!("tidy-do-both", branch, remote = copy.remote.clone()),
        None => crate::msg!("tidy-do-branch", branch),
    });
    let lines: String = lines.iter().map(|l| format!("\n•  {l}")).collect();
    format!("{merged}\n{lines}")
}

fn stopped(merged: &Merged, why: Stop) -> Option<String> {
    let Merged { branch, base, .. } = merged.clone();
    Some(match why {
        Stop::Changes(count) => crate::msg!("tidy-stop-changes", count, branch),
        Stop::Commits => s::TIDY_COMMITS.to_string(),
        Stop::BaseElsewhere => crate::msg!("tidy-stop-base", base),
        Stop::Folder(words) => words,
        Stop::Gone => return None,
    })
}

impl Tab {
    /// The first merged branch still here that the user has not said "Not now" to, and the
    /// commit it is at.
    fn to_tidy(&self, cx: &App) -> Option<(Merged, String)> {
        let state = self.repo.as_ref()?;
        let prefs = app_state::settings(cx).repo(&state.repo.root);
        state.github.merged.iter().find_map(|m| {
            let here = |r: &&crate::git::refs::Ref| {
                r.kind == crate::git::refs::RefKind::Branch && r.name == m.branch
            };
            let key = format!("{} {}", m.branch, state.refs.iter().find(here)?.target);
            (!prefs.tidy_dismissed.contains(&key)).then(|| (m.clone(), key))
        })
    }

    pub(super) fn render_tidy_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (merged, key) = self.to_tidy(cx)?;
        let text = crate::msg!(
            "tidy-merged",
            number = merged.number,
            base = merged.base.clone()
        );
        let free = !self.busy && self.progress.is_none();
        Some(
            crate::ui::pattern::banner(crate::ui::pattern::Tone::Info, cx)
                .child(
                    crate::ui::labels::clip("tidy-text", format!("{}: {text}", merged.branch))
                        .flex_1(),
                )
                .child(crate::ui::toolbar::pointer(
                    button::secondary("tidy-up", Size::Small)
                        .label(s::TIDY)
                        .disabled(!free)
                        .on_click(
                            cx.listener(move |this, _, w, cx| this.ask_tidy(merged.clone(), w, cx)),
                        ),
                    free,
                ))
                .child(crate::ui::toolbar::pointer(
                    button::ghost("tidy-not-now", Size::Small)
                        .label(s::TIDY_NOT_NOW)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.not_tidy(key.clone(), cx);
                        })),
                    true,
                ))
                .into_any_element(),
        )
    }

    fn not_tidy(&mut self, key: String, cx: &mut Context<Self>) {
        let Some(root) = self.root() else { return };
        app_state::update_settings(cx, |s| {
            s.update_repo(&root, |p| {
                p.tidy_dismissed.push(key);
                let extra = p.tidy_dismissed.len().saturating_sub(REMEMBERED);
                p.tidy_dismissed.drain(..extra);
            })
        });
        cx.notify();
    }

    /// Looks at what would go, then asks, or says why nothing can.
    pub(super) fn ask_tidy(&mut self, merged: Merged, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let plan = repo.tidy_plan(&merged).await;
            let _ = this.update_in(cx, |this, window, cx| {
                match plan {
                    Ok(Ok(plan)) if this.unsaved_in(&plan, cx) => {
                        this.op_notice = Some(s::TIDY_UNSAVED.into());
                    }
                    Ok(Ok(plan)) => {
                        let text = steps(&plan);
                        this.confirm_as(
                            window,
                            cx,
                            ButtonVariant::Primary,
                            (s::TIDY_TITLE.get(), s::TIDY_OK.get()),
                            text,
                            move |this, window, cx| this.tidy(plan.clone(), window, cx),
                        );
                    }
                    Ok(Err(why)) => this.op_notice = stopped(&merged, why),
                    Err(e) => this.op_error = Some(error_text(&e)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Whether an editor in a tab on a folder `plan` changes has edits not saved yet: git cannot
    /// see those, and they would go with the folder.
    fn unsaved_in(&self, plan: &Plan, cx: &App) -> bool {
        let folder = plan.worktree.as_ref().unwrap_or(&plan.main);
        let here = self.root().is_some_and(|r| same_path(&r, folder));
        (here && self.editor_dirty()) || app_state::unsaved_edits(folder, Some(self.id), cx)
    }

    fn tidy(&mut self, plan: Plan, window: &mut Window, cx: &mut Context<Self>) {
        // Again: they may have been typed while the question was up.
        if self.unsaved_in(&plan, cx) {
            self.op_notice = Some(s::TIDY_UNSAVED.into());
            cx.notify();
            return;
        }
        let done = Arc::new(std::sync::Mutex::new(Tidied::default()));
        let (told, job) = (done.clone(), plan.clone());
        self.run_long_full(
            s::TIDYING,
            window,
            cx,
            move |r, p| async move {
                let result = r.tidy(&job, &p).await.map_err(|e| error_text(&e))?;
                if let Ok(mut d) = done.lock() {
                    *d = result;
                }
                Ok(())
            },
            move |this, _, cx| {
                let told = told.lock().map(|d| d.clone()).unwrap_or_default();
                let Merged { branch, base, .. } = plan.merged.clone();
                if let Some(st) = this.repo.as_mut() {
                    st.github.merged.retain(|m| m.branch != branch);
                }
                if let Some(folder) = &plan.worktree {
                    this.leave_removed(folder.clone(), plan.main.clone(), cx);
                }
                let mut said = match told.base_left {
                    true => crate::msg!("tidy-done-left", base),
                    false => crate::msg!("tidy-done", branch = branch.clone(), base),
                };
                if told.remote_left {
                    said = format!("{said} {}", crate::msg!("tidy-done-copy", branch));
                }
                this.op_notice = Some(said);
                cx.notify();
            },
            |this, e, _, cx| {
                this.op_error = Some(e);
                cx.notify();
            },
        );
    }

    /// The worktree `folder` is gone: a tab that showed it goes to the main folder, or closes
    /// when another tab shows that already. One with edits typed meanwhile stays, to save them.
    fn leave_removed(&mut self, folder: PathBuf, main: PathBuf, cx: &mut Context<Self>) {
        let here = self.root().is_some_and(|r| same_path(&r, &folder));
        let open = app_state::open_repos(cx)
            .iter()
            .any(|r| same_path(r, &main));
        let moves = here && !open;
        if moves && !self.editor_dirty() {
            self.switch_to_worktree(main, cx);
        }
        cx.defer(move |cx| {
            // A tab on its way to the main folder still counts as showing this one, for as long
            // as opening takes: closing "its" tabs would close that.
            if !moves && !app_state::unsaved_edits(&folder, None, cx) {
                app_state::close_repo_tabs(&folder, cx);
            }
            app_state::update_settings(cx, |s| s.forget_repo(&folder));
        });
    }
}
