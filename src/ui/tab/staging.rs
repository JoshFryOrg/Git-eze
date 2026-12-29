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
use crate::app::repo_view::Discarded;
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
        if self.progress.is_none() {
            self.activity_begin(None, cx);
        }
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
                this.progress = None;
                match &result {
                    Ok(_) => this.activity_written(),
                    Err(_) => this.activity_dropped(),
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
                    this.confirm(
                        window,
                        cx,
                        s::CONFLICT_TITLE.get(),
                        desc,
                        s::STAGE_ANYWAY.get(),
                        then,
                    );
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
            this.doing(s::STAGING, "");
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
        self.doing(s::UNSTAGING, "");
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
            this.doing(s::STAGING, "");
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
        self.doing(s::UNSTAGING, "");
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

    pub(super) fn discard_file(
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
            s::DISCARD_TITLE.get(),
            desc,
            s::DISCARD.get(),
            move |this, window, cx| {
                let e = entry.clone();
                let path = e.path.clone();
                this.doing(s::DISCARDING, &path);
                this.run_write_with(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.discard(&e, staged).await.map_err(|e| e.to_string())
                    },
                    move |this, saved, _, _| this.discarded(saved, path),
                );
            },
        );
    }

    /// Undo offers to put back what was just discarded.
    fn discarded(&mut self, saved: Option<String>, path: String) {
        let head = self.head_id();
        if let (Some(id), Some(state)) = (saved, self.repo.as_mut()) {
            state.discarded.push(Discarded { id, path, head });
        }
    }

    fn ignore(&mut self, pattern: String, window: &mut Window, cx: &mut Context<Self>) {
        self.doing(s::IGNORING, "");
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
        self.text_pick = None;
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
            // Discarding lines rewrites the file: it is saved whole first.
            let path = this
                .diff_open
                .as_ref()
                .filter(|_| action == HunkAction::Discard)
                .map(|s| s.path().to_string());
            let lost = path.clone().unwrap_or_default();
            this.doing(s::APPLYING_LINES, "");
            this.run_write_with(
                window,
                cx,
                move |r| async move {
                    let r = &r;
                    let saved = match &path {
                        Some(p) => r.save_file(p, false).await,
                        None => Ok(None),
                    }
                    .map_err(|e| e.to_string())?;
                    r.apply(&patch, action.target())
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok(saved)
                },
                move |this, saved, _, cx| {
                    this.discarded(saved, lost);
                    this.line_selection = None;
                    this.text_pick = None;
                    cx.notify();
                },
            );
        };
        if action == HunkAction::Discard {
            self.confirm(
                window,
                cx,
                s::DISCARD_HUNK_TITLE.get(),
                s::DISCARD_HUNK.to_string(),
                s::DISCARD.get(),
                run,
            );
        } else {
            run(self, window, cx);
        }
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
        // Built in the order they are drawn: Up and Down step through the rows as built.
        let unstaged = self.file_rows("unstaged", ListKind::Unstaged, unstaged, cx);
        let staged = self.file_rows("staged", ListKind::Staged, staged, cx);
        let lists = div()
            .id("wt-lists")
            // Only the lists, never the commit box below: "j" and "k" are letters there.
            .key_context("Files")
            .track_focus(&self.files_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| window_focus(w, &this.files_focus, cx)),
            )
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
                        .child(heading(crate::msg!("conflicted-nc", nc))),
                )
                .children(conflicted)
            })
            .when(!resolved.is_empty(), |p| {
                p.child(div().flex().child(heading(crate::msg!(
                    "resolved-here-count",
                    count = resolved.len()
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
                    .child(heading(crate::msg!("unstaged-files-nu", nu)))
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
                    .child(heading(crate::msg!("staged-files-ns", ns)))
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary("unstage-all", crate::ui::button::Size::Small)
                            .label(s::UNSTAGE_ALL)
                            .disabled(ns == 0 || self.busy)
                            .on_click(cx.listener(|this, _, w, cx| this.unstage_all(w, cx))),
                        !(ns == 0 || self.busy),
                    )),
            )
            .children(staged);
        let stale = state.status_stale;
        let foot = match state.in_progress {
            Some(op) => self.render_op_box(op, nc, cx).into_any_element(),
            None => self.render_commit_box(cx).into_any_element(),
        };
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(lists)
            .child(foot)
            // A worktree switch shows the old folder's files, dimmed and not clickable, until
            // the new folder's status is read: nothing blanks, nothing acts on the wrong folder.
            .when(stale, |d| {
                d.opacity(0.5)
                    .child(div().id("wt-stale").absolute().inset_0().occlude())
            })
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
                .min_w_0()
                .truncate()
                .italic()
                .text_color(theme.muted_foreground)
                .child(s::UNCOMMITTED)
                .into_any_element()
        } else {
            div().min_w_0().truncate().child(typed).into_any_element()
        }];
        let staged = state.status.as_ref().map_or(0, |s| s.staged().count());
        if staged > 0 {
            out.push(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(s::staged_count(staged))
                    .into_any_element(),
            );
        }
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
        0 => crate::msg!("hunk-removed-new-start", new_start),
        1 => crate::msg!("hunk-line-new-start", new_start),
        n => crate::msg!(
            "hunk-lines-range",
            first = new_start,
            last = new_start + n - 1
        ),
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
        (HunkAction::Stage, false) => s::STAGE_HUNK.get(),
        (HunkAction::Unstage, false) => s::UNSTAGE_HUNK.get(),
        (HunkAction::Discard, false) => s::DISCARD_HUNK_BTN.get(),
        (HunkAction::Stage, true) => s::STAGE_LINES.get(),
        (HunkAction::Unstage, true) => s::UNSTAGE_LINES.get(),
        (HunkAction::Discard, true) => s::DISCARD_LINES.get(),
    }
}

/// Whether hunk and line staging may run. While whitespace is left out the shown hunks are not
/// the real change (their context and counts skip lines that did change), so a patch built from
/// them would stage the wrong thing or fail: the buttons are off and a note says why.
pub(super) fn staging_allowed(ws: crate::git::diff::Whitespace) -> bool {
    !ws.any()
}

mod commit;
pub(in crate::ui::tab) mod folder;
mod menu;
#[cfg(test)]
mod tests;
