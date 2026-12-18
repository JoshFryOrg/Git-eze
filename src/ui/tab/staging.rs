//! The working-tree side of the window: staged and unstaged lists with their buttons and menus,
//! hunk and line staging from the diff, and the commit box. Every write runs off the UI thread and
//! is followed by a refresh.

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::menu::PopupMenu;

use super::*;
use crate::git::hooks::HookedOp;
use crate::git::ops::{self, ApplyTo, CommitOptions, IgnoreKind};
use crate::git::patch::{Direction, FilePatch, PatchError};
use crate::git::repo::Repo;
use crate::ui::zoom::px;

/// Which list a file row belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListKind {
    Commit,
    Unstaged,
    Staged,
    Conflicted,
}

/// What a hunk or line button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HunkAction {
    Stage,
    Unstage,
    Discard,
}

impl HunkAction {
    fn direction(self) -> Direction {
        match self {
            HunkAction::Stage => Direction::Forward,
            HunkAction::Unstage | HunkAction::Discard => Direction::Reverse,
        }
    }
    fn target(self) -> ApplyTo {
        match self {
            HunkAction::Stage => ApplyTo::Index,
            HunkAction::Unstage => ApplyTo::IndexReverse,
            HunkAction::Discard => ApplyTo::WorktreeReverse,
        }
    }
}

/// The summary and description inputs and the commit options.
pub(super) struct CommitBox {
    pub summary: Entity<InputState>,
    pub description: Entity<TextareaState>,
    pub amend: bool,
    pub skip_hooks: bool,
    /// The "Options" disclosure (amend, skip checks) is open; closed by default.
    pub options_open: bool,
    /// The box stashes instead of committing (its Stash tab, maintainer 2026-12-18).
    pub stash_mode: bool,
    _subscriptions: Vec<Subscription>,
}

/// Summary lengths above this are shown as a warning (the common 72-column convention).
const SUMMARY_SOFT_LIMIT: usize = 72;

pub(super) type Then = Rc<dyn Fn(&mut Tab, &mut Window, &mut Context<Tab>)>;

/// The least height, in rems, the working tree's file lists keep beside the commit box: about
/// four rows with their headings.
const FILES_MIN: f32 = 9.;
impl Tab {
    pub(super) fn new_commit_box(window: &mut Window, cx: &mut Context<Self>) -> CommitBox {
        let summary = cx.new(|cx| InputState::new(window, cx).placeholder(s::SUMMARY));
        let description = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 10)
                .placeholder(s::DESCRIPTION)
        });
        let on_event =
            |this: &mut Self, ev: &InputEvent, window: &mut Window, cx: &mut Context<Self>| {
                match ev {
                    InputEvent::Change => cx.notify(),
                    // Ctrl+Enter inside an input is taken by the input itself; it arrives here.
                    InputEvent::PressEnter {
                        secondary: true, ..
                    } => this.commit(false, false, window, cx),
                    _ => {}
                }
            };
        let subs = vec![
            cx.subscribe_in(&summary, window, move |this, _, ev: &InputEvent, w, cx| {
                on_event(this, ev, w, cx)
            }),
            cx.subscribe_in(
                &description,
                window,
                move |this, _, ev: &InputEvent, w, cx| on_event(this, ev, w, cx),
            ),
        ];
        CommitBox {
            summary,
            description,
            amend: false,
            stash_mode: false,
            skip_hooks: false,
            options_open: false,
            _subscriptions: subs,
        }
    }

    /// Runs a write in the background, then refreshes; `on_ok` runs after a success.
    pub(super) fn run_write<F: Future<Output = Result<(), String>> + Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(Repo) -> F + Send + 'static,
        on_ok: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.run_write_with(window, cx, f, move |this, (), window, cx| {
            on_ok(this, window, cx)
        });
    }

    /// As `run_write`, handing a success value to `on_ok` (a delete that needs a second
    /// confirmation, for example). An error is shown in the banner; the progress banner of a
    /// long command is cleared either way.
    pub(super) fn run_write_with<
        T: Send + 'static,
        F: Future<Output = Result<T, String>> + Send + 'static,
    >(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(Repo) -> F + Send + 'static,
        on_ok: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.run_write_full(window, cx, f, on_ok, |this, e, _, _| {
            this.op_error = Some(e)
        });
    }

    /// As `run_write_with`, with `on_err` deciding how a failure is shown (a failing hook gets
    /// its own banner with Retry).
    pub(super) fn run_write_full<
        T: Send + 'static,
        F: Future<Output = Result<T, String>> + Send + 'static,
    >(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(Repo) -> F + Send + 'static,
        on_ok: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
        on_err: impl FnOnce(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        self.busy = true;
        self.op_error = None;
        self.op_notice = None;
        self.hook_failure = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            // The write is awaited: no thread waits while git runs.
            let result = f(repo).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                if let Some((label, _)) = this.progress.take()
                    && result.is_ok()
                {
                    this.progress_done = Some(super::branches::done_label(label));
                }
                // Rows move after a write; the pointer's row is found again on its next move.
                this.hovered_row = None;
                match result {
                    Ok(v) => on_ok(this, v, window, cx),
                    Err(e) => on_err(this, e, window, cx),
                }
                this.refresh_soon(cx);
                if let Some(src) = this.diff_open.clone()
                    && !matches!(
                        src,
                        PatchSource::Commit { .. }
                            | PatchSource::Compare { .. }
                            | PatchSource::Range { .. }
                            | PatchSource::Between { .. }
                    )
                {
                    this.open_diff(src, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Refreshes after a write here: this view now (or right after the running refresh), and
    /// every other tab or window showing the same repository.
    pub(super) fn refresh_soon(&mut self, cx: &mut Context<Self>) {
        self.refresh_soon_local(cx);
        if let Some(root) = self.root() {
            let me = self.id;
            cx.defer(move |cx| super::app_state::repo_changed(root, Some(me), cx));
        }
    }

    /// Refreshes this view now, or right after the refresh already running.
    pub(crate) fn refresh_soon_local(&mut self, cx: &mut Context<Self>) {
        if self.repo.as_ref().is_some_and(|s| s.refreshing) {
            self.refresh_pending = true;
        } else {
            self.refresh(cx);
        }
    }

    /// A confirm dialog for a destructive action (a danger button); `on_ok` runs when the user
    /// agrees.
    pub(super) fn confirm(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        title: &'static str,
        description: String,
        ok: &'static str,
        on_ok: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Danger,
            (title, ok),
            description,
            on_ok,
        );
    }

    /// As `confirm`, with the OK button's look chosen: `Primary` for a preview before a safe
    /// action. `words` is (title, OK label).
    pub(super) fn confirm_as(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        variant: ButtonVariant,
        words: (&'static str, &'static str),
        description: String,
        on_ok: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let (title, ok) = words;
        let weak = cx.entity().downgrade();
        let on_ok: Then = Rc::new(on_ok);
        let main = if matches!(variant, ButtonVariant::Danger) {
            crate::ui::modal::Main::Danger
        } else {
            crate::ui::modal::Main::Primary
        };
        crate::ui::modal::ask(
            window,
            cx,
            crate::ui::modal::Ask {
                title: title.into(),
                ok: ok.into(),
                main,
            },
            move |_, _| crate::ui::modal::text(description.clone()),
            None,
            move |window, cx| {
                let _ = weak.update(cx, |this, cx| on_ok(this, window, cx));
            },
        );
    }

    /// Checks `paths` for conflict markers off the UI thread, asks before going on if any has
    /// them, then runs `then`.
    fn with_marker_check(
        &mut self,
        paths: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        cx.spawn_in(window, async move |this, cx| {
            let marked: Vec<String> = cx
                .background_spawn(async move {
                    paths
                        .into_iter()
                        .filter(|p| {
                            repo.read_worktree_file(p)
                                .is_some_and(|t| ops::has_conflict_markers(&t))
                        })
                        .collect()
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if marked.is_empty() {
                    then(this, window, cx);
                } else {
                    let desc = format!("{}\n{}", s::CONFLICT_DESC, marked.join("\n"));
                    this.confirm(window, cx, s::CONFLICT_TITLE, desc, s::STAGE_ANYWAY, then);
                }
            });
        })
        .detach();
    }

    pub(super) fn stage_paths(
        &mut self,
        paths: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = paths.clone();
        self.with_marker_check(paths, window, cx, move |this, window, cx| {
            let p = p.clone();
            this.run_write(
                window,
                cx,
                move |r| async move {
                    let r = &r;
                    r.stage(&p).await.map_err(|e| e.to_string())
                },
                |_, _, _| {},
            );
        });
    }

    fn unstage_paths(&mut self, paths: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                r.unstage(&paths).await.map_err(|e| e.to_string())
            },
            |_, _, _| {},
        );
    }

    fn unstaged_paths(&self) -> Vec<String> {
        self.repo
            .as_ref()
            .and_then(|s| s.status.as_ref())
            .map(|st| st.unstaged().map(|f| f.path.clone()).collect())
            .unwrap_or_default()
    }

    pub(super) fn stage_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.unstaged_paths();
        if paths.is_empty() {
            return;
        }
        self.with_marker_check(paths, window, cx, |this, window, cx| {
            this.run_write(
                window,
                cx,
                move |r| async move {
                    let r = &r;
                    r.stage_all().await.map_err(|e| e.to_string())
                },
                |_, _, _| {},
            );
        });
    }

    pub(super) fn unstage_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                r.unstage_all().await.map_err(|e| e.to_string())
            },
            |_, _, _| {},
        );
    }

    /// The Stash tab's button: stashes every change, untracked included, under the title and
    /// description typed in the box, then clears the box.
    fn stash_from_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.commit_box.summary.read(cx).value().trim().to_string();
        let body = self
            .commit_box
            .description
            .read(cx)
            .value()
            .trim()
            .to_string();
        let message = if body.is_empty() {
            title
        } else {
            format!("{title}\n\n{body}")
        };
        self.run_write(
            window,
            cx,
            move |r| async move {
                r.stash_push(&message, true)
                    .await
                    .map_err(|e| super::branches::error_text(&e))
            },
            |this, window, cx| {
                this.commit_box
                    .summary
                    .update(cx, |i, cx| i.set_value("", window, cx));
                this.commit_box
                    .description
                    .update(cx, |i, cx| i.set_value("", window, cx));
            },
        );
    }

    /// Stashes this one file's changes, leaving the rest.
    fn stash_file(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        self.run_write(
            window,
            cx,
            move |r| async move {
                r.stash_path(&path)
                    .await
                    .map_err(|e| super::branches::error_text(&e))
            },
            |_, _, _| {},
        );
    }

    /// Opens the file's change in the user's diff tool (git's `diff.tool`).
    fn open_difftool(
        &mut self,
        path: String,
        staged: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_write(
            window,
            cx,
            move |r| async move {
                r.open_difftool(&path, staged)
                    .await
                    .map_err(|e| super::branches::error_text(&e))
            },
            |_, _, _| {},
        );
    }

    /// Saves the file's change as a patch, where the user picks.
    fn save_file_patch(
        &mut self,
        path: String,
        staged: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let root = state.repo.root.clone();
        let name = format!(
            "{}.patch",
            std::path::Path::new(&path)
                .file_name()
                .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned())
        );
        let picked = cx.prompt_for_new_path(&root, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(file))) = picked.await {
                let _ = this.update_in(cx, |this, window, cx| {
                    let shown = file.display().to_string();
                    this.run_write(
                        window,
                        cx,
                        move |r| async move {
                            r.create_file_patch(&path, staged, &file)
                                .await
                                .map_err(|e| super::branches::error_text(&e))
                        },
                        move |this, _, _| {
                            this.op_notice = Some(format!("{} {shown}", s::PATCH_SAVED))
                        },
                    );
                });
            }
        })
        .detach();
    }

    /// Deletes the file from the folder, after asking.
    fn delete_file(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.repo.as_ref().map(|s| s.repo.root.clone()) else {
            return;
        };
        let desc = format!("{path}\n\n{}", s::DELETE_FILE_BODY);
        self.confirm(
            window,
            cx,
            s::DELETE_FILE_TITLE,
            desc,
            s::DELETE_FILE,
            move |this, window, cx| {
                let (root, path) = (root.clone(), path.clone());
                this.run_write(
                    window,
                    cx,
                    move |_| async move {
                        crate::app::file_edit::delete(&root, &path).map_err(|e| format!("{e:?}"))
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    fn discard_file(
        &mut self,
        entry: FileEntry,
        staged: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let desc = format!("{}\n\n{}", entry.path, s::DISCARD_FILE);
        self.confirm(
            window,
            cx,
            s::DISCARD_TITLE,
            desc,
            s::DISCARD,
            move |this, window, cx| {
                let e = entry.clone();
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.discard(&e, staged).await.map_err(|e| e.to_string())
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    fn ignore(&mut self, pattern: String, window: &mut Window, cx: &mut Context<Self>) {
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                r.add_to_gitignore(&pattern).map_err(|e| e.to_string())
            },
            |_, _, _| {},
        );
    }

    /// The patch for the lines selected in the diff, or why there is none.
    fn selection_patch(&self, action: HunkAction) -> Result<String, PatchError> {
        let fp = self.staging_patch().ok_or(PatchError::Empty)?;
        let lines: Vec<_> = self
            .selected_lines()
            .into_iter()
            .filter(|&(h, i)| fp.hunks[h].lines.get(i).is_some_and(|l| l.is_change()))
            .collect();
        if lines.is_empty() {
            return Err(PatchError::NothingSelected);
        }
        fp.select(&lines, action.direction())
    }

    /// Sets the summary's conventional type (N2g), adding the branch's issue key in front when
    /// the summary has none yet.
    pub(super) fn set_commit_type(
        &mut self,
        ty: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::app::commit_help;
        let current = self.commit_box.summary.read(cx).value().to_string();
        let mut next = commit_help::with_type(&current, ty);
        if let Some(key) = self
            .current_branch()
            .as_deref()
            .and_then(commit_help::issue_key)
            && !current.contains(&key)
        {
            next = format!("{key}: {next}");
        }
        self.commit_box
            .summary
            .update(cx, |i, cx| i.set_value(next, window, cx));
        cx.notify();
    }

    /// Puts the branch's issue key (`ABC-123: `) in front of the summary (N2g).
    pub(super) fn insert_issue_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let branch = self.current_branch();
        let Some(prefix) = crate::app::commit_help::prefill(branch.as_deref()) else {
            self.op_notice = Some(s::COMMIT_NO_KEY.to_string());
            cx.notify();
            return;
        };
        let current = self.commit_box.summary.read(cx).value().to_string();
        if current.starts_with(&prefix) {
            return;
        }
        self.commit_box.summary.update(cx, |i, cx| {
            i.set_value(format!("{prefix}{current}"), window, cx)
        });
        cx.notify();
    }

    /// Fills the description from git's `commit.template` (comment lines left out), read off
    /// the UI thread; an empty description only, so nothing typed is replaced.
    pub(super) fn use_commit_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let text = async move {
                repo.commit_template()
                    .await
                    .and_then(|t| crate::app::commit_help::template_text(&t))
            }
            .await;
            let _ = this.update_in(cx, |this, window, cx| {
                match text {
                    None => this.op_notice = Some(s::COMMIT_NO_TEMPLATE.to_string()),
                    Some(t) => {
                        let d = this.commit_box.description.read(cx).value().to_string();
                        if d.trim().is_empty() {
                            this.commit_box
                                .description
                                .update(cx, |i, cx| i.set_value(t, window, cx));
                        } else {
                            this.op_notice = Some(s::COMMIT_TEMPLATE_KEPT.to_string());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Stages (or, in a staged diff, unstages) the selected lines: the keyboard's way to the
    /// selection buttons (N2c). Discarding stays a button, with its confirmation.
    pub(super) fn stage_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let pick = self
            .hunk_actions()
            .iter()
            .copied()
            .find(|a| *a != HunkAction::Discard)
            .map(|a| (a, self.selection_patch(a)));
        match pick {
            Some((a, Ok(p))) => self.apply_patch(p, a, window, cx),
            Some((_, Err(e))) => {
                self.op_notice = Some(match e {
                    PatchError::NothingSelected => s::SELECT_LINES_HINT.to_string(),
                    e => e.to_string(),
                });
                cx.notify();
            }
            None => {}
        }
    }

    /// Moves the line selection's moving end to the next (or previous) changed line, keeping its
    /// anchor, so Shift+Down from nothing selects the first change and goes on extending.
    pub(super) fn step_line_selection(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(fp) = self.diff_shown.as_ref() else {
            return;
        };
        let changes: Vec<(usize, usize)> = fp
            .hunks
            .iter()
            .enumerate()
            .flat_map(|(h, hunk)| {
                hunk.lines
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.is_change())
                    .map(move |(i, _)| (h, i))
            })
            .collect();
        let Some(&first) = changes.first() else {
            return;
        };
        let next = match self.line_selection {
            None => first,
            Some((_, head)) if down => changes.iter().copied().find(|&c| c > head).unwrap_or(head),
            Some((_, head)) => changes
                .iter()
                .rev()
                .copied()
                .find(|&c| c < head)
                .unwrap_or(head),
        };
        let anchor = self.line_selection.map_or(next, |(a, _)| a);
        self.line_selection = Some((anchor, next));
        self.scroll_diff_to(next);
        cx.notify();
    }

    /// The patch hunk and line staging build from: only while the diff shows the real change
    /// (not the whole file, and no whitespace left out).
    fn staging_patch(&self) -> Option<&FilePatch> {
        staging_allowed(self.diff_ws())
            .then_some(self.diff_patch.as_ref())
            .flatten()
    }

    /// Which hunk and line buttons the open diff gets: working-tree diffs only.
    fn hunk_actions(&self) -> &'static [HunkAction] {
        match self.diff_open.as_ref() {
            Some(PatchSource::Unstaged { .. }) => &[HunkAction::Stage, HunkAction::Discard],
            Some(PatchSource::Untracked { .. }) => &[HunkAction::Stage],
            Some(PatchSource::Staged { .. }) => &[HunkAction::Unstage],
            _ => &[],
        }
    }

    /// The buttons on hunk `ix`'s divider (none outside the working tree, or while staging by
    /// hunk is off).
    pub(super) fn hunk_buttons(&self, ix: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.staging_patch().is_none() {
            return Vec::new();
        }
        self.hunk_actions()
            .iter()
            .map(|&a| {
                crate::ui::toolbar::pointer(
                    crate::ui::button::icon(
                        SharedString::from(format!("hunk-{a:?}-{ix}")),
                        hunk_icon(a),
                        hunk_button_label(a, false),
                        false,
                    )
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(p) = this.staging_patch().and_then(|f| f.hunk_patch(ix)) {
                            this.apply_patch(p, a, window, cx);
                        }
                    })),
                    !self.busy,
                )
                .into_any_element()
            })
            .collect()
    }

    fn apply_patch(
        &mut self,
        patch: String,
        action: HunkAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let run = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let patch = patch.clone();
            this.run_write(
                window,
                cx,
                move |r| async move {
                    let r = &r;
                    r.apply(&patch, action.target())
                        .await
                        .map_err(|e| e.to_string())
                },
                |this, _, cx| {
                    this.line_selection = None;
                    cx.notify();
                },
            );
        };
        if action == HunkAction::Discard {
            self.confirm(
                window,
                cx,
                s::DISCARD_HUNK_TITLE,
                s::DISCARD_HUNK.to_string(),
                s::DISCARD,
                run,
            );
        } else {
            run(self, window, cx);
        }
    }

    fn set_amend(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_box.amend = on;
        cx.notify();
        let empty = self.commit_box.summary.read(cx).value().trim().is_empty();
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if !on || !empty || state.commits.is_empty() {
            return;
        }
        let repo = state.repo.clone();
        cx.spawn_in(window, async move |this, cx| {
            let msg = async move { repo.last_message().await }.await;
            let _ = this.update_in(cx, |this, window, cx| match msg {
                Ok(m) => {
                    let (summary, body) = split_message(&m);
                    this.commit_box
                        .summary
                        .update(cx, |i, cx| i.set_value(summary, window, cx));
                    this.commit_box
                        .description
                        .update(cx, |i, cx| i.set_value(body, window, cx));
                    cx.notify();
                }
                Err(e) => {
                    this.op_error = Some(e.to_string());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Commits the staged changes (or everything, with `stage_all`), then pushes if asked.
    pub(super) fn commit(
        &mut self,
        stage_all: bool,
        push: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_with(stage_all, push, None, window, cx);
    }

    /// As `commit`; `skip_hooks` overrides the commit box's own choice (Retry from a failed hook's
    /// banner). Hook output streams into the progress banner.
    pub(super) fn commit_with(
        &mut self,
        stage_all: bool,
        push: bool,
        skip_hooks: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let Some(st) = self.repo.as_ref().and_then(|s| s.status.clone()) else {
            return;
        };
        let summary = self.commit_box.summary.read(cx).value().trim().to_string();
        let body = self
            .commit_box
            .description
            .read(cx)
            .value()
            .trim()
            .to_string();
        if summary.is_empty() {
            self.op_error = Some(s::NEED_SUMMARY.into());
            cx.notify();
            return;
        }
        let amend = self.commit_box.amend;
        if !stage_all && !amend && st.staged().next().is_none() {
            self.op_error = Some(s::NOTHING_STAGED.into());
            cx.notify();
            return;
        }
        let message = if body.is_empty() {
            summary
        } else {
            format!("{summary}\n\n{body}")
        };
        let opts = CommitOptions {
            amend,
            skip_hooks: skip_hooks.unwrap_or(self.commit_box.skip_hooks),
        };
        let has_upstream = st.branch.upstream.is_some();
        let committed_root = self.root();
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let committed_root = committed_root.clone();
            let message = message.clone();
            // Which step failed, so a failing hook is named for the right operation.
            let failed_at = std::sync::Arc::new(std::sync::Mutex::new(None));
            let failed = failed_at.clone();
            let clear = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.commit_box.amend = false;
                this.commit_box
                    .summary
                    .update(cx, |i, cx| i.set_value("", window, cx));
                this.commit_box
                    .description
                    .update(cx, |i, cx| i.set_value("", window, cx));
            };
            this.run_long_full(
                if push {
                    s::COMMITTING_AND_PUSHING
                } else {
                    s::COMMITTING
                },
                window,
                cx,
                move |r, p| async move {
                    let (r, p) = (&r, &p);
                    {
                        let mark = |op| {
                            if let Ok(mut f) = failed.lock() {
                                *f = Some(op);
                            }
                        };
                        if stage_all {
                            r.stage_all().await.map_err(|e| e.to_string())?;
                        }
                        r.commit_streamed(&message, opts, p).await.map_err(|e| {
                            mark(HookedOp::Commit);
                            super::branches::error_text(&e)
                        })?;
                        if push {
                            r.push_branch_with(has_upstream, false, opts.skip_hooks, p)
                                .await
                                .map_err(|e| {
                                    mark(HookedOp::Push);
                                    super::branches::error_text(&e)
                                })?;
                        }
                        Ok(())
                    }
                },
                move |this, w, cx| {
                    clear(this, w, cx);
                    if push && this.root() == committed_root {
                        this.offer_push_signin(w, cx);
                    }
                },
                move |this, e, window, cx| {
                    let op = failed_at.lock().ok().and_then(|f| *f);
                    match op {
                        Some(HookedOp::Commit) => this.report_hook_failure(
                            HookedOp::Commit,
                            e,
                            Rc::new(move |this, skip, w, cx| {
                                this.commit_with(false, push, Some(skip), w, cx)
                            }),
                            cx,
                        ),
                        Some(HookedOp::Push) => {
                            // The commit was made: only the push is retried.
                            clear(this, window, cx);
                            if this.signin_after_push_failure(&e, false, window, cx) {
                                return;
                            }
                            this.report_hook_failure(
                                HookedOp::Push,
                                e,
                                Rc::new(|this, skip, w, cx| this.push_with(false, skip, w, cx)),
                                cx,
                            )
                        }
                        None => this.op_error = Some(e),
                    }
                },
            );
        };
        if stage_all {
            self.with_marker_check(self.unstaged_paths(), window, cx, go);
        } else {
            go(self, window, cx);
        }
    }

    pub(super) fn on_commit(
        &mut self,
        _: &CommitStaged,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit(false, false, window, cx);
    }

    pub(super) fn on_stage_and_commit(
        &mut self,
        _: &StageAllAndCommit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit(true, false, window, cx);
    }

    pub(super) fn on_stage_all(
        &mut self,
        _: &StageAll,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stage_all(window, cx);
    }

    pub(super) fn on_unstage_all(
        &mut self,
        _: &UnstageAll,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.unstage_all(window, cx);
    }

    /// The Stage / Unstage button shown on a hovered row.
    pub(super) fn row_action(
        &self,
        kind: ListKind,
        path: String,
        key: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if kind == ListKind::Conflicted {
            return Some(
                crate::ui::button::primary(("row-action", key), crate::ui::button::Size::Small)
                    .label(s::RESOLVE)
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_conflict(path.clone(), window, cx);
                    }))
                    .into_any_element(),
            );
        }
        let (label, stage) = match kind {
            ListKind::Unstaged | ListKind::Conflicted => (s::STAGE, true),
            ListKind::Staged => (s::UNSTAGE, false),
            ListKind::Commit => return None,
        };
        Some(
            crate::ui::button::secondary(("row-action", key), crate::ui::button::Size::Small)
                .label(label)
                .disabled(self.busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    if stage {
                        this.stage_paths(vec![path.clone()], window, cx);
                    } else {
                        this.unstage_paths(vec![path.clone()], window, cx);
                    }
                }))
                .into_any_element(),
        )
    }

    /// The right-click menu on a file row.
    pub(super) fn file_menu(
        &self,
        kind: ListKind,
        path: String,
        cx: &mut Context<Self>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let weak = cx.entity().downgrade();
        let state = self.repo.as_ref().expect("repo open");
        let root: PathBuf = state.repo.root.clone();
        let entry = state
            .status
            .as_ref()
            .and_then(|st| st.files.iter().find(|f| f.path == path).cloned());
        let has_tool = state.merge_tool.is_some();
        // A commit's file list belongs to the selected commit; the others to the working tree.
        let (rev, gone) = match kind {
            ListKind::Commit => {
                let id = state.selected_commit().map(|c| c.id.clone());
                let gone = state.commit_files.as_ref().is_some_and(|(cid, files)| {
                    Some(cid) == id.as_ref()
                        && files.iter().any(|f| f.path == path && f.status == 'D')
                });
                (id, gone)
            }
            _ => (
                None,
                entry
                    .as_ref()
                    .is_some_and(|e| matches!(&e.state, FileState::Untracked)),
            ),
        };
        let explore_items = self.file_explore_items(rev, &path, gone, cx);
        let lfs_items = self.lfs_file_items(&path, cx);
        move |menu, window, cx| {
            let mut menu = menu;
            let item = |label: &'static str, f: Then| {
                let weak = weak.clone();
                crate::ui::menus::item(label).on_click(move |_, window, cx| {
                    let f = f.clone();
                    let _ = weak.update(cx, |this, cx| f(this, window, cx));
                })
            };
            if let Some(entry) = entry.clone()
                && kind != ListKind::Commit
            {
                let p = entry.path.clone();
                if kind == ListKind::Conflicted {
                    let (a, b, c, d) = (p.clone(), p.clone(), p.clone(), p.clone());
                    menu = menu
                        .item(item(
                            s::RESOLVE,
                            Rc::new(move |this, w, cx| this.open_conflict(a.clone(), w, cx)),
                        ))
                        .item(item(
                            s::TAKE_OURS_FILE,
                            Rc::new(move |this, w, cx| {
                                this.resolve_path(b.clone(), w, cx, move |r, p| async move {
                                    let (r, p) = (&r, &p);
                                    r.take_side(p, crate::git::conflict::Side::Ours).await
                                })
                            }),
                        ))
                        .item(item(
                            s::TAKE_THEIRS_FILE,
                            Rc::new(move |this, w, cx| {
                                this.resolve_path(c.clone(), w, cx, move |r, p| async move {
                                    let (r, p) = (&r, &p);
                                    r.take_side(p, crate::git::conflict::Side::Theirs).await
                                })
                            }),
                        ));
                    if has_tool {
                        menu = menu.item(item(
                            s::OPEN_MERGE_TOOL,
                            Rc::new(move |this, w, cx| this.run_merge_tool(d.clone(), w, cx)),
                        ));
                    }
                    menu = menu.item(item(
                        s::MARK_RESOLVED,
                        Rc::new(move |this, w, cx| this.stage_paths(vec![p.clone()], w, cx)),
                    ));
                } else if kind == ListKind::Staged {
                    menu = menu.item(item(
                        s::UNSTAGE,
                        Rc::new(move |this, w, cx| this.unstage_paths(vec![p.clone()], w, cx)),
                    ));
                } else {
                    menu = menu.item(item(
                        s::STAGE,
                        Rc::new(move |this, w, cx| this.stage_paths(vec![p.clone()], w, cx)),
                    ));
                }
                if kind != ListKind::Conflicted {
                    let e = entry.clone();
                    let staged = kind == ListKind::Staged;
                    menu = menu.item(item(
                        s::DISCARD,
                        Rc::new(move |this, w, cx| this.discard_file(e.clone(), staged, w, cx)),
                    ));
                }
                if kind != ListKind::Conflicted {
                    let staged = kind == ListKind::Staged;
                    let ep = entry.path.clone();
                    let (a, b, c, d) = (ep.clone(), ep.clone(), ep.clone(), ep);
                    menu = menu
                        .item(item(
                            s::STASH_FILE,
                            Rc::new(move |this, w, cx| this.stash_file(a.clone(), w, cx)),
                        ))
                        .item(item(
                            s::OPEN_DIFF_TOOL,
                            Rc::new(move |this, w, cx| {
                                this.open_difftool(b.clone(), staged, w, cx)
                            }),
                        ))
                        .item(item(
                            s::CREATE_FILE_PATCH,
                            Rc::new(move |this, w, cx| {
                                this.save_file_patch(c.clone(), staged, w, cx)
                            }),
                        ))
                        .item(item(
                            s::DELETE_FILE,
                            Rc::new(move |this, w, cx| this.delete_file(d.clone(), w, cx)),
                        ));
                }
                if kind == ListKind::Unstaged {
                    let (weak, ipath) = (weak.clone(), entry.path.clone());
                    menu = crate::ui::menus::sub(
                        menu.separator(),
                        s::IGNORE_SUBMENU,
                        window,
                        cx,
                        move |mut m, _, _| {
                            for (k, pattern) in ops::ignore_choices(&ipath) {
                                let label = match k {
                                    IgnoreKind::File => s::IGNORE_FILE,
                                    IgnoreKind::Folder => s::IGNORE_FOLDER,
                                    IgnoreKind::Extension => s::IGNORE_EXT,
                                };
                                let weak = weak.clone();
                                m = m.item(crate::ui::menus::item(label).on_click(
                                    move |_, w, cx| {
                                        let p = pattern.clone();
                                        let _ = weak.update(cx, |this, cx| this.ignore(p, w, cx));
                                    },
                                ));
                            }
                            m
                        },
                    );
                }
                menu = lfs_items(menu.separator());
            }
            menu = explore_items(menu).separator();
            let full = root.join(&path);
            let text = path.clone();
            menu = menu.item(
                crate::ui::menus::item(s::COPY_PATH).on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                }),
            );
            // The working-tree copy: from a commit's list too, while the file is still there.
            let editable = !gone || kind != ListKind::Commit;
            let (pe, po, weak) = (path.clone(), path.clone(), weak.clone());
            crate::ui::menus::sub(menu, s::OPEN_SUBMENU, window, cx, move |m, _, _| {
                let (pe, po, we, wo) = (pe.clone(), po.clone(), weak.clone(), weak.clone());
                let m = if editable {
                    m.item(
                        crate::ui::menus::item(s::EDIT_FILE).on_click(move |_, w, cx| {
                            let _ = we.update(cx, |this, cx| this.edit_file(pe.clone(), w, cx));
                        }),
                    )
                    .item(
                        crate::ui::menus::item(s::OPEN_IN_EDITOR).on_click(move |_, _, cx| {
                            let _ = wo.update(cx, |this, cx| this.open_in_editor(po.clone(), cx));
                        }),
                    )
                } else {
                    m
                };
                let (f, full) = (full.clone(), full.clone());
                m.item(
                    crate::ui::menus::item(s::OPEN_FILE).on_click(move |_, _, _| {
                        if let Err(e) = ops::open_with_os(&f) {
                            tracing::warn!("could not open {}: {e}", f.display());
                        }
                    }),
                )
                .item(
                    crate::ui::menus::item(s::SHOW_IN_FOLDER).on_click(move |_, _, _| {
                        if let Err(e) = ops::show_in_folder(&full) {
                            tracing::warn!("could not show {}: {e}", full.display());
                        }
                    }),
                )
            })
        }
    }

    /// The line buttons above a working-tree diff (each hunk's own buttons sit on its divider),
    /// or why staging by line is off.
    pub(super) fn render_hunk_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let actions = self.hunk_actions();
        // The rendered view (Markdown, a table) has no lines to select.
        let rendered = self
            .diff_render
            .as_ref()
            .is_some_and(|(src, _)| self.diff_open.as_ref() == Some(src));
        if actions.is_empty() || rendered {
            return None;
        }
        let bar = div()
            .id("hunk-bar")
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(theme.border);
        let note = |t: String| div().text_xs().text_color(theme.muted_foreground).child(t);
        // Hiding whitespace changes the hunks: built from them, a patch would not match the file.
        if !staging_allowed(self.diff_ws()) {
            return Some(
                bar.child(note(s::STAGING_OFF_WHITESPACE.to_string()))
                    .into_any_element(),
            );
        }
        self.diff_patch.as_ref()?;
        let selection: Vec<(HunkAction, Result<String, PatchError>)> = actions
            .iter()
            .map(|&a| (a, self.selection_patch(a)))
            .collect();
        if !selection.iter().any(|(_, p)| p.is_ok()) {
            let reason = match &selection[0].1 {
                Err(PatchError::NothingSelected) | Ok(_) => s::SELECT_LINES_HINT.to_string(),
                Err(e) => e.to_string(),
            };
            return Some(bar.child(note(reason)).into_any_element());
        }
        let mut bar = bar;
        for (a, patch) in selection {
            let ok = patch.is_ok();
            bar = bar.child(crate::ui::toolbar::pointer(
                crate::ui::button::icon(
                    SharedString::from(format!("sel-{a:?}")),
                    hunk_icon(a),
                    hunk_button_label(a, true),
                    false,
                )
                .disabled(!ok || self.busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Ok(p) = this.selection_patch(a) {
                        this.apply_patch(p, a, window, cx);
                    }
                })),
                ok && !self.busy,
            ));
        }
        Some(bar.into_any_element())
    }

    /// The right pane for the working tree: the two lists and the commit box.
    pub(super) fn render_working_tree(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let Some(st) = &state.status else {
            return crate::ui::pattern::loading(s::LOADING, cx).into_any_element();
        };
        let heading = |t: String| {
            div()
                .flex_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(t)
        };
        let conflicted: Vec<(String, String, PatchSource)> = st
            .files
            .iter()
            .filter(|f| matches!(f.state, FileState::Conflicted { .. }))
            .map(|f| {
                (
                    "U".into(),
                    f.path.clone(),
                    PatchSource::Unstaged {
                        path: f.path.clone(),
                    },
                )
            })
            .collect();
        let staged: Vec<(String, String, PatchSource)> = st
            .staged()
            .map(|f| {
                (
                    badge(f, true),
                    f.path.clone(),
                    PatchSource::Staged {
                        path: f.path.clone(),
                    },
                )
            })
            .collect();
        let unstaged: Vec<(String, String, PatchSource)> = st
            .unstaged()
            .filter(|f| !matches!(f.state, FileState::Conflicted { .. }))
            .map(|f| {
                let src = if matches!(f.state, FileState::Untracked) {
                    PatchSource::Untracked {
                        path: f.path.clone(),
                    }
                } else {
                    PatchSource::Unstaged {
                        path: f.path.clone(),
                    }
                };
                (badge(f, false), f.path.clone(), src)
            })
            .collect();
        let clean = st
            .files
            .iter()
            .all(|f| matches!(f.state, FileState::Ignored));
        let (nc, ns, nu) = (conflicted.len(), staged.len(), unstaged.len());
        let resolved = self.resolved_rows(cx);
        let conflicted = self.file_rows("conflicted", ListKind::Conflicted, conflicted, cx);
        let staged = self.file_rows("staged", ListKind::Staged, staged, cx);
        let unstaged = self.file_rows("unstaged", ListKind::Unstaged, unstaged, cx);
        let lists = div()
            .id("wt-lists")
            .flex_1()
            .min_h(rems(FILES_MIN))
            .overflow_y_scrollbar()
            .p_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().flex().justify_end().child(self.view_toggle(cx)))
            .when(clean, |p| {
                p.child(div().text_color(theme.muted_foreground).child(s::CLEAN))
            })
            // `heading` grows along a row (beside its button); alone in this column it would grow
            // downwards and push its files to the bottom, so each sits in a row of its own.
            .when(nc > 0, |p| {
                p.child(
                    div()
                        .flex()
                        .child(heading(format!("{} ({nc})", s::CONFLICTED))),
                )
                .children(conflicted)
            })
            .when(!resolved.is_empty(), |p| {
                p.child(div().flex().child(heading(format!(
                    "{} ({})",
                    s::RESOLVED_HERE,
                    resolved.len()
                ))))
                .children(resolved)
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x_2()
                    .gap_y_1()
                    .pt_2()
                    .child(heading(format!("{} ({nu})", s::UNSTAGED_FILES)))
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary("stage-all", crate::ui::button::Size::Small)
                            .label(s::STAGE_ALL)
                            .disabled(nu + nc == 0 || self.busy)
                            .on_click(cx.listener(|this, _, w, cx| this.stage_all(w, cx))),
                        !(nu + nc == 0 || self.busy),
                    )),
            )
            .children(unstaged)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x_2()
                    .gap_y_1()
                    .pt_3()
                    .child(heading(format!("{} ({ns})", s::STAGED_FILES)))
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary("unstage-all", crate::ui::button::Size::Small)
                            .label(s::UNSTAGE_ALL)
                            .disabled(ns == 0 || self.busy)
                            .on_click(cx.listener(|this, _, w, cx| this.unstage_all(w, cx))),
                        !(ns == 0 || self.busy),
                    )),
            )
            .children(staged);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(lists)
            .child(self.render_commit_box(cx))
            .into_any_element()
    }

    /// Files resolved here while conflicts are open, each with "Put back in conflict…".
    fn resolved_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        state
            .resolved
            .iter()
            .enumerate()
            .map(|(i, path)| {
                let p = path.clone();
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .child(
                        div()
                            .w(px(14.))
                            .flex_none()
                            .text_color(theme.success)
                            .child("✓"),
                    )
                    .child(clip(SharedString::from(format!("resolved-{i}")), path.clone()).flex_1())
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary(("reopen", i), crate::ui::button::Size::Small)
                            .label(s::REOPEN_CONFLICT)
                            .disabled(self.busy)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.reopen_conflict(p.clone(), w, cx)
                            })),
                        !(self.busy),
                    ))
                    .into_any_element()
            })
            .collect()
    }

    /// Claude's message, greyed: streaming text first, then the answer with Use / Discard.
    fn render_ai_draft(
        &self,
        theme: &gpui_kit::component::Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let d = self.ai_draft.as_ref()?;
        let done = d.answer.is_some();
        let text = d.shown();
        let small = crate::ui::button::Size::Small;
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .border_1()
                .border_color(theme.border)
                .radius_box()
                .child(
                    div()
                        .id("ai-draft-text")
                        .max_h(rems(10.))
                        .overflow_y_scroll()
                        .text_sm()
                        .italic()
                        .text_color(theme.muted_foreground)
                        .child(SharedString::from(if text.is_empty() {
                            s::AI_WRITING.to_string()
                        } else {
                            text
                        })),
                )
                .when(done, |el| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(s::AI_DRAFT_HINT),
                    )
                    .child(
                        crate::ui::pattern::dialog_footer()
                            .child(
                                crate::ui::button::secondary("ai-draft-discard", small)
                                    .label(s::AI_DISCARD)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.ai_discard_draft(cx)),
                                    ),
                            )
                            .child(
                                crate::ui::button::primary("ai-draft-use", small)
                                    .label(s::AI_USE_MESSAGE)
                                    .tooltip(
                                        crate::ui::keymap::commands()
                                            .iter()
                                            .find(|c| c.id == "ai-accept-message")
                                            .map(crate::ui::keymap::shown_keys)
                                            .unwrap_or_default(),
                                    )
                                    .on_click(
                                        cx.listener(|this, _, w, cx| this.ai_use_draft(w, cx)),
                                    ),
                            ),
                    )
                })
                .into_any_element(),
        )
    }

    /// The "Message help" menu (N2g): a conventional type, the branch's issue key, git's commit
    /// template.
    fn render_commit_box(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let show_ai = self.ai_available(cx);
        let theme = cx.theme().clone();
        let b = &self.commit_box;
        let len = b.summary.read(cx).value().chars().count();
        let amend = b.amend;
        let options = b.options_open || b.skip_hooks;
        let busy = self.busy;
        let stash = b.stash_mode;
        let show_ai = show_ai && !stash;
        let ai_draft = if stash {
            None
        } else {
            self.render_ai_draft(&theme, cx)
        };
        // Shrinks and scrolls on a short panel rather than squeezing the file lists above it
        // (they keep `FILES_MIN`).
        let inner = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    // Commit or Stash: what the box below does (maintainer, 2026-12-18).
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .map(crate::ui::size::gap)
                            .child(
                                crate::ui::button::choice(
                                    "box-commit",
                                    !stash,
                                    crate::ui::button::Size::Small,
                                )
                                .label(s::BOX_COMMIT)
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.commit_box.stash_mode = false;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                crate::ui::button::choice(
                                    "box-stash",
                                    stash,
                                    crate::ui::button::Size::Small,
                                )
                                .label(s::BOX_STASH)
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.commit_box.stash_mode = true;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(if len > SUMMARY_SOFT_LIMIT {
                                theme.warning
                            } else {
                                theme.muted_foreground
                            })
                            .child(len.to_string()),
                    ),
            )
            .children(ai_draft)
            // The AI draft sits beside the summary it writes, as an icon (maintainer, 2026-12-17).
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&b.summary).cleanable(true)),
                    )
                    .when(show_ai, |d| {
                        d.child(crate::ui::toolbar::pointer(
                            crate::ui::button::icon(
                                "ai-message",
                                crate::ui::icons::AI,
                                format!("{}: {}", s::AI_MESSAGE, s::AI_MESSAGE_TIP),
                                false,
                            )
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, w, cx| this.ai_commit_message(w, cx))),
                            !busy,
                        ))
                    }),
            )
            .child(Textarea::new(&b.description))
            .map(|d| {
                if stash {
                    d.child(
                        crate::ui::toolbar::pointer(
                            crate::ui::button::primary(
                                "stash-box",
                                crate::ui::button::Size::Regular,
                            )
                            .w_full()
                            .label(if busy { s::WORKING } else { s::STASH_CHANGES })
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, w, cx| this.stash_from_box(w, cx))),
                            !busy,
                        )
                        .w_full(),
                    )
                } else {
                    d // Skip-checks sits behind "Options", closed by default; it stays open while ticked
                        // so a choice in effect is never hidden.
                        // In a row of its own so the column does not stretch it and centre its label.
                        .child(
                            div().flex().child(
                                crate::ui::button::ghost(
                                    "commit-options",
                                    crate::ui::button::Size::Small,
                                )
                                .label(s::COMMIT_OPTIONS)
                                .icon(if options {
                                    crate::ui::icons::DISCLOSURE_OPEN
                                } else {
                                    crate::ui::icons::DISCLOSURE_CLOSED
                                })
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.commit_box.options_open =
                                            !this.commit_box.options_open;
                                        cx.notify();
                                    },
                                )),
                            ),
                        )
                        .when(options, |d| {
                            d.child(
                                div()
                                    .id("skip-hooks-wrap")
                                    .tooltip(crate::ui::menus::tip(s::SKIP_HOOKS_TIP))
                                    .child(
                                        Checkbox::new("skip-hooks")
                                            .label(s::SKIP_HOOKS)
                                            .checked(b.skip_hooks)
                                            .on_click(cx.listener(
                                                |this, checked: &bool, _, cx| {
                                                    this.commit_box.skip_hooks = *checked;
                                                    cx.notify();
                                                },
                                            )),
                                    ),
                            )
                        })
                        // Amend is always in view, right above the button it changes (maintainer, 2026-12-18).
                        .child(
                            Checkbox::new("amend")
                                .label(s::AMEND)
                                .checked(amend)
                                .on_click(cx.listener(|this, checked: &bool, w, cx| {
                                    this.set_amend(*checked, w, cx)
                                })),
                        )
                        .child(
                            crate::ui::toolbar::pointer(
                                crate::ui::button::primary(
                                    "commit",
                                    crate::ui::button::Size::Regular,
                                )
                                .w_full()
                                .label(if busy {
                                    s::WORKING
                                } else if amend {
                                    s::AMEND_BTN
                                } else {
                                    s::COMMIT_BTN
                                })
                                .disabled(busy)
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.commit(false, false, w, cx)),
                                ),
                                !busy,
                            )
                            .w_full(),
                        )
                        // "Stage all and commit" is gone (maintainer, 2026-12-18): "Stage all changes" sits
                        // above the file list. A button in a flex row needs `min_w_0` or its label runs off.
                        .child(
                            div()
                                .flex()
                                .map(crate::ui::size::gap)
                                .when(self.panels.detail < layout::BUTTON_ROW_MIN, |d| {
                                    d.flex_col()
                                })
                                .child(
                                    crate::ui::toolbar::pointer(
                                        crate::ui::button::secondary(
                                            "commit-push",
                                            crate::ui::button::Size::Small,
                                        )
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .label(s::COMMIT_AND_PUSH)
                                        .disabled(busy)
                                        .on_click(
                                            cx.listener(|this, _, w, cx| {
                                                this.commit(false, true, w, cx)
                                            }),
                                        ),
                                        !busy,
                                    )
                                    // The wrapper shares the row, not only the button inside it: two
                                    // full-width wrappers ran past the panel's right edge.
                                    .flex_1()
                                    .min_w_0(),
                                ),
                        )
                }
            });
        div()
            .flex_shrink(1.)
            .min_h_0()
            .flex()
            .flex_col()
            .child(div().id("commit-box").overflow_y_scrollbar().child(inner))
    }

    /// The working-tree row at the top of the graph: the summary being typed (or a placeholder)
    /// and counts of modified, added and deleted files.
    pub(super) fn wip_row_content(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let typed = self.commit_box.summary.read(cx).value().trim().to_string();
        let (m, a, d) = state.status.as_ref().map_or((0, 0, 0), |s| s.counts());
        let count = |sym: &str, n: usize, color: Hsla| {
            div()
                .flex_none()
                .text_xs()
                .text_color(color)
                .child(format!("{sym}{n}"))
                .into_any_element()
        };
        // The ring that marks this row is drawn in the graph column (`graph_view::wip_cell`).
        let mut out = vec![if typed.is_empty() {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .italic()
                .text_color(theme.muted_foreground)
                .child(s::WIP)
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(typed)
                .into_any_element()
        }];
        if m > 0 {
            out.push(count("✎ ", m, theme.yellow));
        }
        if a > 0 {
            out.push(count("+ ", a, theme.green));
        }
        if d > 0 {
            out.push(count("− ", d, theme.red));
        }
        out
    }
}

/// A hunk's header row in plain words: "Lines 10–24", "Line 3", or "Lines removed near line 7",
/// then the function or section git names, if any. The diff shows a thin divider, not `@@`.
pub(super) fn hunk_label(new_start: usize, new_count: usize, section: &str) -> String {
    let lines = match new_count {
        0 => format!("{} {new_start}", s::HUNK_REMOVED),
        1 => format!("{} {new_start}", s::HUNK_LINE),
        n => format!("{} {new_start}\u{2013}{}", s::HUNK_LINES, new_start + n - 1),
    };
    match section.trim() {
        "" => lines,
        sec => format!("{lines} \u{b7} {sec}"),
    }
}

/// Splits a commit message into its summary line and the body after the blank line.
pub(super) fn split_message(m: &str) -> (String, String) {
    match m.split_once('\n') {
        Some((first, rest)) => (first.trim().to_string(), rest.trim().to_string()),
        None => (m.trim().to_string(), String::new()),
    }
}

/// A hunk or line button's words.
/// The icon of a staging action (its name is the tooltip, `hunk_button_label`).
fn hunk_icon(a: HunkAction) -> gpui_kit::assets::IconName {
    match a {
        HunkAction::Stage => crate::ui::icons::STAGE,
        HunkAction::Unstage => crate::ui::icons::UNSTAGE,
        HunkAction::Discard => crate::ui::icons::DISCARD,
    }
}

fn hunk_button_label(a: HunkAction, lines: bool) -> &'static str {
    match (a, lines) {
        (HunkAction::Stage, false) => s::STAGE_HUNK,
        (HunkAction::Unstage, false) => s::UNSTAGE_HUNK,
        (HunkAction::Discard, false) => s::DISCARD_HUNK_BTN,
        (HunkAction::Stage, true) => s::STAGE_LINES,
        (HunkAction::Unstage, true) => s::UNSTAGE_LINES,
        (HunkAction::Discard, true) => s::DISCARD_LINES,
    }
}

/// Whether hunk and line staging may run. While whitespace is left out the shown hunks are not
/// the real change (their context and counts skip lines that did change), so a patch built from
/// them would stage the wrong thing or fail: the buttons are off and a note says why.
pub(super) fn staging_allowed(ws: crate::git::diff::Whitespace) -> bool {
    !ws.any()
}

#[cfg(test)]
mod tests {
    use super::{hunk_label, split_message, staging_allowed};
    use crate::git::diff::Whitespace;

    #[test]
    fn staging_by_hunk_is_off_while_any_whitespace_is_hidden() {
        assert!(staging_allowed(Whitespace::default()));
        for ws in [
            Whitespace {
                all: true,
                ..Default::default()
            },
            Whitespace {
                space_change: true,
                ..Default::default()
            },
            Whitespace {
                blank_lines: true,
                ..Default::default()
            },
            Whitespace {
                cr_at_eol: true,
                ..Default::default()
            },
        ] {
            assert!(!staging_allowed(ws), "{ws:?}");
        }
    }

    #[test]
    fn hunk_rows_say_which_lines() {
        assert_eq!(hunk_label(10, 15, ""), "Lines 10\u{2013}24");
        assert_eq!(hunk_label(3, 1, " fn main()"), "Line 3 \u{b7} fn main()");
        assert_eq!(hunk_label(7, 0, ""), "Lines removed near line 7");
    }

    #[test]
    fn splits_summary_and_body() {
        assert_eq!(split_message("one"), ("one".into(), String::new()));
        assert_eq!(
            split_message("sum\n\nbody line\n\nmore"),
            ("sum".into(), "body line\n\nmore".into())
        );
    }
}
