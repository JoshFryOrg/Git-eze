//! Worktrees, submodules, Git LFS and bare repositories: the WORKTREES and SUBMODULES sections of
//! the left panel with their menus, "Create worktree from here…", switching the window to another
//! worktree, the LFS banner and file-menu items, the submodule and LFS views above a diff, and the
//! repository settings page (LFS storage, prune, locks). Writes go through `run_write` /
//! `run_long`, reads through `read_extras` on every refresh.

use gpui_kit::component::WindowExt as _;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_kit::component::Disableable as _;

use super::branches::error_text;
use super::*;
use crate::app::repo_view::{JoshState, LfsState};
use crate::git::lfs::{self, Pointer};
use crate::git::submodule::{SubState, Submodule, Summary};
use crate::git::worktree::{self, Start, Worktree};
mod lfs_view;

/// Other worktrees whose status is read on each refresh (one `git status` each).
const MAX_WORKTREE_STATUS: usize = 8;

/// What a refresh reads for this module, off the UI thread.
pub(super) struct Extras {
    worktrees: Vec<Worktree>,
    changes: HashMap<PathBuf, usize>,
    submodules: Vec<Submodule>,
    lfs: LfsState,
    josh: JoshState,
}

pub(super) async fn read_extras(
    repo: &Repo,
    status: &crate::git::status::Status,
    attrs: impl std::future::Future<Output = String>,
) -> Extras {
    let worktrees = repo.worktrees().await.unwrap_or_default();
    let mut changes = HashMap::new();
    for w in worktrees
        .iter()
        .filter(|w| !w.bare && w.prunable.is_none() && !worktree::same_path(&w.path, &repo.root))
        .take(MAX_WORKTREE_STATUS)
    {
        if let Ok(n) = repo.worktree_changes(&w.path).await {
            changes.insert(w.path.clone(), n);
        }
    }
    let mut submodules = repo.submodules().await.unwrap_or_default();
    for s in &mut submodules {
        s.dirty = status.dirty_submodules.contains(&s.path);
    }
    // Read off the UI thread by the caller (`Tab::refresh`).
    let attrs = attrs.await;
    let patterns = lfs::tracked_patterns(&attrs);
    let mut l = LfsState {
        used: !patterns.is_empty(),
        patterns,
        ..Default::default()
    };
    if l.used && !repo.bare {
        l.version = repo.lfs_version().await;
        if l.version.is_some() {
            l.ready = repo.lfs_filter_ready().await;
            l.files = repo
                .lfs_files()
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|f| f.name)
                .collect();
        }
    }
    let view = crate::josh::view_of(&repo.root);
    let source = view
        .as_ref()
        .map_or(repo.root.clone(), |v| v.source.clone());
    let josh = JoshState {
        program: crate::josh::locate(),
        views: crate::josh::views_root()
            .map(|r| crate::josh::list_views(&r, &source))
            .unwrap_or_default(),
        view,
    };
    Extras {
        worktrees,
        changes,
        submodules,
        lfs: l,
        josh,
    }
}

impl Extras {
    pub(super) fn apply(self, state: &mut RepoState) {
        state.worktrees = self.worktrees;
        state.worktree_changes = self.changes;
        state.submodules = self.submodules;
        // Locks are read only on request (a network call): keep the last answer.
        let locks = state.lfs.locks.take();
        state.lfs = self.lfs;
        state.lfs.locks = locks;
        state.josh = self.josh;
    }
}

/// One LFS item of a file menu.
#[derive(Clone)]
pub(super) enum LfsItem {
    Track(&'static str, String),
    Untrack(String),
    Lock(String),
    Unlock(String),
    /// Someone else's lock, with its owner: broken only after a confirm.
    Break(String, String),
}

/// What Settings' Repository group shows, read when Settings opens (phase S3).
#[derive(Default)]
pub(super) struct RepoPage {
    /// Bytes in the local LFS store, once measured.
    pub(super) store_bytes: Option<u64>,
    /// `josh --version`, read when the page opens.
    pub(super) josh_version: Option<String>,
    /// GitHub accounts across gh config folders, once read (phase 13d).
    pub(super) accounts: Option<Vec<crate::forge::github::accounts::Account>>,
    /// This repository's local sign-in and identity settings, once read.
    pub(super) signin: Option<crate::git::credentials::LocalSignin>,
}

/// What is shown above (or instead of) a diff for a submodule or an LFS file.
pub(super) enum DiffExtra {
    Submodule {
        path: String,
        summary: Option<Summary>,
    },
    Lfs {
        old: Option<Pointer>,
        new: Option<Pointer>,
        /// The real content of an image, written to the cache folder for the preview.
        preview: Option<Result<PathBuf, String>>,
    },
    /// Any other binary file (and every image, archive, PDF and video): what each side is.
    File(Box<super::file_preview::FileView>),
}

/// The file path a patch source is about.
pub(super) fn source_path(source: &PatchSource) -> String {
    source.path().to_string()
}

impl Tab {
    /// WORKTREES (when there is more than the main one) and SUBMODULES (when there are any).
    pub(super) fn render_worktree_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(state) = self.repo.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if state.worktrees.len() > 1 {
            out.push(
                self.section_header(
                    "worktrees",
                    crate::ui::icons::WORKTREE,
                    crate::msg!("worktrees-count", count = state.worktrees.len()),
                    cx,
                )
                .into_any_element(),
            );
            if self.section_open("worktrees") {
                for (ix, w) in state.worktrees.iter().enumerate() {
                    out.push(self.worktree_row(ix, w.clone(), cx));
                }
            }
        }
        if !state.submodules.is_empty() {
            out.push(
                self.section_header(
                    "submodules",
                    crate::ui::icons::SUBMODULE,
                    crate::msg!("submodules-count", count = state.submodules.len()),
                    cx,
                )
                .into_any_element(),
            );
            if self.section_open("submodules") {
                for (ix, sm) in state.submodules.iter().enumerate() {
                    out.push(self.submodule_row(ix, sm.clone(), cx));
                }
            }
        }
        out
    }

    fn worktree_row(&self, ix: usize, w: Worktree, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let current = worktree::same_path(&w.path, &state.repo.root);
        let changes = if current {
            state.status.as_ref().map(|s| s.files.len())
        } else {
            state.worktree_changes.get(&w.path).copied()
        };
        let branch = match (&w.branch, w.bare) {
            (Some(b), _) => b.clone(),
            (None, true) => s::RS_BARE.to_string(),
            (None, false) => s::WT_DETACHED.to_string(),
        };
        let switching = !current && self.switching_to().is_some_and(|to| to == branch);
        let mut tip = w.path.display().to_string();
        if current {
            tip.push_str(&format!("\n{}", s::WT_CURRENT));
        }
        match changes {
            Some(0) => tip.push_str(&format!("\n{}", s::WT_CLEAN)),
            Some(n) => tip.push_str(&format!("\n{}", s::ws_changed(n))),
            None => {}
        }
        if let Some(r) = &w.locked {
            tip.push_str(&format!(
                "\n{}{}",
                s::WT_LOCKED,
                if r.is_empty() {
                    String::new()
                } else {
                    format!(": {r}")
                }
            ));
        }
        if w.prunable.is_some() {
            tip.push_str(&format!("\n{}", s::WT_PRUNABLE));
        }
        let menu = worktree_menu(cx.entity().downgrade(), w.clone(), current, ix == 0);
        let path = w.path.clone();
        div()
            .id(("worktree", ix))
            .flex()
            .min_h(rems(crate::ui::layout::ROW_BUTTON_H))
            .items_center()
            .gap_1()
            .px_2()
            .radius_row()
            .cursor_pointer()
            .hover(|d| d.bg(theme.list_hover))
            .when(switching, |d| d.child(crate::ui::pattern::spinner(cx)))
            .child(
                // The tree marks a linked worktree only; the main folder (first in git's list) has
                // its home mark here too (maintainer, 2026-12-30). The current row is told by its
                // bold name, not by colour (maintainer, 2026-12-18).
                crate::ui::icons::inline(if ix == 0 {
                    crate::ui::icons::MAIN_FOLDER
                } else {
                    crate::ui::icons::WORKTREE
                })
                .text_color(theme.muted_foreground),
            )
            // The branch first, as everywhere else; the worktree's folder after it, faded, so
            // the two names are not mistaken for each other (maintainer, 2026-12-18).
            .child(
                // Bold and faded on the text only: a style on the row passes down into its
                // right-click menu (maintainer, 2026-12-18).
                crate::ui::labels::clip_with_tip(("wt-branch", ix), branch, tip.clone())
                    .flex_shrink(1.)
                    .when(current, |d| d.font_weight(FontWeight::BOLD))
                    .when(w.prunable.is_some(), |d| {
                        d.text_color(theme.muted_foreground)
                    }),
            )
            .child(
                crate::ui::labels::clip_with_tip(("wt-name", ix), w.name(), tip)
                    .flex_1()
                    .when(current, |d| d.font_weight(FontWeight::BOLD))
                    .text_xs()
                    .text_color(theme.muted_foreground),
            )
            .when_some(changes.filter(|n| *n > 0), |d, n| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.warning)
                        .child(format!("✎{n}")),
                )
            })
            .when(w.locked.is_some(), |d| {
                d.child(
                    crate::ui::icons::inline(crate::ui::icons::LOCKED)
                        .text_color(theme.muted_foreground),
                )
            })
            .when(w.prunable.is_some(), |d| {
                d.child(
                    crate::ui::icons::inline(crate::ui::icons::WARNING).text_color(theme.warning),
                )
            })
            // Delete from the list itself, where it may be (not the main one, nor this one).
            .when(
                ix != 0 && !current && w.locked.is_none() && w.prunable.is_none(),
                |d| {
                    let w = w.clone();
                    d.child(
                        crate::ui::button::icon(
                            ("wt-remove", ix),
                            crate::ui::icons::DELETE,
                            s::WT_REMOVE,
                            false,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.remove_worktree(w.clone(), window, cx)
                            },
                        )),
                    )
                },
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                if e.click_count() == 2 && !current {
                    this.open_worktree(path.clone(), super::tools::Target::Here, w, cx);
                }
            }))
            .context_menu(crate::ui::menus::full(menu))
            .into_any_element()
    }

    fn submodule_row(&self, ix: usize, sm: Submodule, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (word, color) = match sm.state {
            SubState::UpToDate => (s::SUB_UP_TO_DATE, theme.muted_foreground),
            SubState::NotInitialised => (s::SUB_NOT_INIT, theme.muted_foreground),
            SubState::OutOfDate => (s::SUB_OUT_OF_DATE, theme.warning),
            SubState::Conflicted => (s::SUB_CONFLICT, theme.danger),
        };
        let mark = match sm.state {
            SubState::UpToDate => "",
            SubState::NotInitialised => "○",
            SubState::OutOfDate => "↕",
            SubState::Conflicted => "!",
        };
        let mut tip = format!(
            "{}\n{word}\n{}",
            sm.path,
            &sm.commit[..sm.commit.len().min(8)]
        );
        if sm.dirty {
            tip.push_str(&format!("\n{}", s::SUB_DIRTY));
        }
        let weak = cx.entity().downgrade();
        let p = sm.path.clone();
        let initialised = sm.state != SubState::NotInitialised;
        let menu = move |menu: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>| {
            let (w1, w2, w3, p1, p2, p3) = (
                weak.clone(),
                weak.clone(),
                weak.clone(),
                p.clone(),
                p.clone(),
                p.clone(),
            );
            menu.item(
                crate::ui::menus::item(s::SUB_OPEN)
                    .disabled(!initialised)
                    .on_click(move |_, _, cx| {
                        let _ = w1.update(cx, |this, cx| this.open_submodule(&p1, cx));
                    }),
            )
            .item(
                crate::ui::menus::item(s::SUB_UPDATE).on_click(move |_, w, cx| {
                    let _ = w2.update(cx, |this, cx| {
                        this.update_submodules(Some(p2.clone()), w, cx)
                    });
                }),
            )
            .item(
                crate::ui::menus::item(s::SUB_UPDATE_ALL).on_click(move |_, w, cx| {
                    let _ = w3.update(cx, |this, cx| this.update_submodules(None, w, cx));
                }),
            )
            .separator()
            .item(
                crate::ui::menus::item(s::WT_COPY_PATH).on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(p3.clone()))
                }),
            )
        };
        let open = sm.path.clone();
        div()
            .id(("submodule", ix))
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .radius_row()
            .cursor_pointer()
            .hover(|d| d.bg(theme.list_hover))
            .child(
                crate::ui::icons::inline(crate::ui::icons::SUBMODULE)
                    .text_color(theme.muted_foreground),
            )
            .child(
                crate::ui::labels::clip_with_tip(("sub-name", ix), sm.path.clone(), tip).flex_1(),
            )
            .when(!mark.is_empty(), |d| {
                d.child(div().flex_none().text_xs().text_color(color).child(mark))
            })
            .when(sm.dirty, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.warning)
                        .child("✎"),
                )
            })
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                if e.click_count() == 2 && initialised {
                    this.open_submodule(&open, cx);
                }
            }))
            .context_menu(crate::ui::menus::full(menu))
            .into_any_element()
    }

    // Worktree actions

    /// Shows another worktree of the same repository in this window. Per-window views tied to
    /// the old one (history, blame, a diff, the editors) are closed by `open`.
    pub(super) fn switch_to_worktree(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.announce_worktree(&path, cx);
        self.close_diff(cx);
        self.rebase = None;
        self.split = None;
        self.conflict = None;
        self.repo_page = None;
        self.open(path, cx);
    }

    /// Says a switch to another worktree of this repository has begun, as a branch switch does:
    /// it lasts until the refresh that shows the new folder. Another repository's folder has its
    /// own "opening" screen and says nothing here.
    pub(super) fn announce_worktree(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if worktree::same_path(path, &state.repo.root) {
            return;
        }
        let Some(w) = state
            .worktrees
            .iter()
            .find(|w| worktree::same_path(&w.path, path))
        else {
            return;
        };
        let to = w.branch.clone().unwrap_or_else(|| w.name());
        self.doing(s::SWITCHING, &to);
        self.activity_begin(None, cx);
    }

    /// Opens a worktree here, in a new tab or in a new window; one already open is brought forward.
    pub(super) fn open_worktree(
        &mut self,
        path: PathBuf,
        target: super::tools::Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if target == super::tools::Target::Here {
            self.close_diff(cx);
            self.rebase = None;
            self.split = None;
            self.conflict = None;
            self.repo_page = None;
        }
        self.open_repo_in(path, target, window, cx);
    }

    /// After a worktree is made: where to open it, here, in a new tab or a new window.
    pub(super) fn offer_open_worktree(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use super::tools::Target;
        let weak = cx.entity().downgrade();
        // A plain dialog (not an alert) so a click outside closes it like every pop-up.
        window.open_dialog(cx, move |alert, _, _| {
            let choice = |id: &'static str, label: &'static str, target: Target| {
                let (weak, path) = (weak.clone(), path.clone());
                crate::ui::button::choice(
                    id,
                    target == Target::Here,
                    crate::ui::button::Size::Regular,
                )
                .label(label)
                .on_click(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.open_worktree(path.clone(), target, window, cx)
                    });
                    window.close_dialog(cx);
                })
            };
            alert
                .title(s::WT_CREATED_TITLE)
                .child(
                    div().text_sm().child(
                        path.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| path.display().to_string()),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(choice("wt-open-here", s::WT_OPEN_HERE.get(), Target::Here))
                        .child(choice("wt-open-tab", s::WT_NEW_TAB.get(), Target::NewTab))
                        .child(choice(
                            "wt-open-window",
                            s::WT_NEW_WINDOW.get(),
                            Target::NewWindow,
                        )),
                )
                .footer(
                    crate::ui::pattern::dialog_footer().child(
                        crate::ui::button::secondary(
                            "wt-not-now",
                            crate::ui::button::Size::Regular,
                        )
                        .label(s::WT_NOT_NOW)
                        .on_click(|_, w, cx| w.close_dialog(cx)),
                    ),
                )
        });
    }

    fn open_submodule(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(dir) = self.repo.as_ref().map(|s| s.repo.submodule_dir(path)) else {
            return;
        };
        self.switch_to_worktree(dir, cx);
    }

    fn update_submodules(
        &mut self,
        path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_long(s::SUB_UPDATING, window, cx, move |r, p| async move {
            let (r, p) = (&r, &p);
            r.update_submodules(path.as_deref(), p).await
        });
    }

    fn lock_worktree(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt(
            window,
            cx,
            s::WT_LOCK_TITLE.get(),
            vec![(s::WT_LOCK_REASON.get(), String::new())],
            s::WT_LOCK_OK.get(),
            move |this, v, window, cx| {
                let (path, reason) = (path.clone(), v[0].clone());
                this.doing(s::UPDATING_FOLDER, "");
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.lock_worktree(&path, &reason)
                            .await
                            .map_err(|e| error_text(&e))
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    fn unlock_worktree(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.doing(s::UPDATING_FOLDER, "");
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                r.unlock_worktree(&path).await.map_err(|e| error_text(&e))
            },
            |_, _, _| {},
        );
    }

    fn prune_worktrees(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.doing(s::UPDATING_FOLDER, "");
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                r.prune_worktrees().await.map_err(|e| error_text(&e))
            },
            |_, _, _| {},
        );
    }

    /// Remove, confirmed; when git refuses because of changes, a second confirm forces it.
    fn remove_worktree(&mut self, w: Worktree, window: &mut Window, cx: &mut Context<Self>) {
        let branch = w.branch.clone().unwrap_or_else(|| s::WT_DETACHED.into());
        let desc = format!("{}\n{}\n{branch}", w.name(), s::WT_REMOVE_BODY);
        self.confirm(
            window,
            cx,
            s::WT_REMOVE_TITLE.get(),
            desc,
            s::WT_REMOVE_OK.get(),
            move |this, window, cx| {
                let path = w.path.clone();
                this.doing(s::REMOVING_FOLDER, "");
                this.run_write_with(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        match r.remove_worktree(&path, false).await {
                            Ok(()) => Ok(false),
                            Err(e) if worktree::is_dirty_error(&e) => Ok(true),
                            Err(e) => Err(error_text(&e)),
                        }
                    },
                    {
                        let path = w.path.clone();
                        let branch = w.branch.clone();
                        move |this, dirty: bool, window, cx| {
                            if !dirty {
                                let path = path.clone();
                                cx.defer(move |cx| {
                                    app_state::close_repo_tabs(&path, None, cx);
                                    app_state::update_settings(cx, |s| s.forget_repo(&path));
                                });
                                this.offer_branch_delete(branch.clone(), window, cx);
                                return;
                            }
                            let branch = branch.clone();
                            let path = path.clone();
                            this.confirm(
                                window,
                                cx,
                                s::WT_FORCE_TITLE.get(),
                                crate::msg!(
                                    "wt-force-body-name",
                                    name = path
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_else(|| path.display().to_string())
                                ),
                                s::WT_FORCE_OK.get(),
                                move |this, window, cx| {
                                    let (path, branch) = (path.clone(), branch.clone());
                                    this.doing(s::REMOVING_FOLDER, "");
                                    this.run_write(
                                        window,
                                        cx,
                                        {
                                            let path = path.clone();
                                            move |r| async move {
                                                r.remove_worktree(&path, true)
                                                    .await
                                                    .map_err(|e| error_text(&e))
                                            }
                                        },
                                        move |this, window, cx| {
                                            let path = path.clone();
                                            cx.defer(move |cx| {
                                                app_state::close_repo_tabs(&path, None, cx);
                                                app_state::update_settings(cx, |s| {
                                                    s.forget_repo(&path)
                                                });
                                            });
                                            this.offer_branch_delete(branch.clone(), window, cx);
                                        },
                                    );
                                },
                            );
                        }
                    },
                );
            },
        );
    }

    /// After a worktree is removed, its branch is free: offer to delete it too (the usual
    /// delete, which says what would be lost; Cancel keeps it).
    fn offer_branch_delete(
        &mut self,
        branch: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(b) = branch {
            self.ask_delete_branch(b, None, window, cx);
        }
    }

    /// "Create worktree from here…" on a branch (`branch` set) or a commit: pick the parent
    /// folder, then the folder name and (for a commit, or a branch already checked out) a new
    /// branch; the window opens the new worktree after.
    pub(super) fn create_worktree(
        &mut self,
        at: String,
        branch: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        // An existing branch can be used only when no worktree holds it.
        let held = branch.as_ref().is_some_and(|b| {
            state
                .worktrees
                .iter()
                .any(|w| w.branch.as_deref() == Some(b))
        });
        let repo_name = state.repo.name();
        let suggested = format!(
            "{repo_name}-{}",
            branch
                .clone()
                .unwrap_or_else(|| at[..at.len().min(8)].to_string())
                .replace('/', "-")
        );
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(s::WT_CREATE_PICK.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(parent) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let mut fields = vec![(s::WT_CREATE_FOLDER.get(), suggested.clone())];
                fields.push(match (&branch, held) {
                    (Some(_), false) => (s::WT_CREATE_BRANCH.get(), String::new()),
                    _ => (s::WT_CREATE_NEW_BRANCH.get(), String::new()),
                });
                let (at, branch, parent) = (at.clone(), branch.clone(), parent.clone());
                this.prompt(
                    window,
                    cx,
                    s::WT_CREATE_TITLE.get(),
                    fields,
                    s::WT_CREATE_OK.get(),
                    move |this, v, window, cx| {
                        let path = parent.join(&v[0]);
                        let start = match (&branch, v[1].is_empty()) {
                            (Some(b), true) if !held => Start::Branch(b.clone()),
                            (_, true) => {
                                this.op_error = Some(s::WT_NEEDS_BRANCH.into());
                                cx.notify();
                                return;
                            }
                            (_, false) => Start::NewBranch {
                                name: v[1].clone(),
                                at: at.clone(),
                            },
                        };
                        let open = path.clone();
                        this.doing(s::ADDING_FOLDER, "");
                        this.run_write(
                            window,
                            cx,
                            move |r| async move {
                                let r = &r;
                                {
                                    if let Start::NewBranch { name, .. } = &start {
                                        r.check_branch_name(name)
                                            .await
                                            .map_err(|e| error_text(&e))?;
                                    }
                                    r.add_worktree(&path, &start)
                                        .await
                                        .map_err(|e| error_text(&e))
                                }
                            },
                            move |this, w, cx| this.offer_open_worktree(open.clone(), w, cx),
                        );
                    },
                );
            });
        })
        .detach();
    }

    /// Before checking out a branch: when another worktree holds it, switch this tab to that
    /// worktree, with no question (maintainer, 2026-12-18: a double-click means "show me that
    /// branch"). Returns true when it handled the checkout.
    pub(super) fn follow_held_branch(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(w) = self
            .repo
            .as_ref()
            .and_then(|s| s.held_elsewhere(name))
            .cloned()
        else {
            return false;
        };
        self.open_worktree(w.path.clone(), super::tools::Target::Here, window, cx);
        true
    }

    // LFS

    // Above a diff

    // Settings' Repository group: its data

    /// Reads what Settings' Repository group shows (LFS, sign-in, josh) into `repo_page`.
    pub(super) fn load_repo_page(&mut self, cx: &mut Context<Self>) {
        self.repo_page = Some(RepoPage::default());
        self.read_lfs_locks(cx);
        self.read_accounts(cx);
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if let Some(program) = state.josh.program.clone() {
            let log = state.repo.git.log.clone();
            cx.spawn(async move |this, cx| {
                let v =
                    async move { crate::josh::Josh::new(program, log).version().await.ok() }.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(p) = this.repo_page.as_mut() {
                        p.josh_version = v;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        if !state.lfs.used {
            cx.notify();
            return;
        }
        let repo = state.repo.clone();
        cx.spawn(async move |this, cx| {
            let store = repo.lfs_store().await;
            // Walking the store adds up file sizes on disk: the background pool, no program.
            let bytes = match store {
                Ok(p) => {
                    cx.background_spawn(async move { lfs::folder_size(&p) })
                        .await
                }
                Err(_) => 0,
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(p) = this.repo_page.as_mut() {
                    p.store_bytes = Some(bytes);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
}

/// Where an LFS image preview's real bytes come from: git's answer, or a working-tree file.
pub(super) enum LfsBytes {
    Got(Vec<u8>),
    File(PathBuf),
}

/// The real bytes of an LFS image for the preview: git is awaited here; a working-tree file is
/// only named, for `lfs_store` to read off the UI thread.
pub(super) async fn lfs_bytes(
    repo: &Repo,
    source: &PatchSource,
    path: &str,
) -> Result<LfsBytes, String> {
    Ok(match source {
        PatchSource::Commit { id, .. } => LfsBytes::Got(
            repo.lfs_content(id, path)
                .await
                .map_err(|e| error_text(&e))?,
        ),
        PatchSource::Unstaged { .. }
        | PatchSource::Untracked { .. }
        | PatchSource::Compare { .. } => LfsBytes::File(repo.root.join(path)),
        PatchSource::Staged { .. } => LfsBytes::Got(
            repo.lfs_content("", path)
                .await
                .map_err(|e| error_text(&e))?,
        ),
        PatchSource::Range { .. } | PatchSource::Between { .. } | PatchSource::Blob { .. } => {
            return Err(String::new());
        }
    })
}

/// Writes an LFS image's bytes into the cache folder by content id (disk only: run off the UI
/// thread).
pub(super) fn lfs_store(bytes: LfsBytes, path: &str, oid: &str) -> Result<PathBuf, String> {
    let bytes = match bytes {
        LfsBytes::Got(b) => b,
        LfsBytes::File(f) => std::fs::read(f).map_err(|e| e.to_string())?,
    };
    if lfs::parse_pointer(&bytes).is_some() {
        return Err(String::new());
    }
    let dir = crate::app::settings::cache_dir()
        .ok_or_else(String::new)?
        .join("lfs-preview");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let file = dir.join(format!("{oid}.{ext}"));
    if !file.exists() {
        std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    }
    Ok(file)
}

/// A menu action on the workspace.
type WsAction = Box<dyn Fn(&mut Tab, &mut Window, &mut Context<Tab>)>;

/// The right-click menu of a worktree row.
fn worktree_menu(
    weak: WeakEntity<Tab>,
    w: Worktree,
    current: bool,
    main: bool,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, _, _| {
        let act = |label: &'static str, f: WsAction| {
            let weak = weak.clone();
            let f = std::rc::Rc::new(f);
            crate::ui::menus::item(label).on_click(move |_, window, cx| {
                let f = f.clone();
                let _ = weak.update(cx, |this, cx| f(this, window, cx));
            })
        };
        let (p1, p2, p3, w5) = (w.path.clone(), w.path.clone(), w.path.clone(), w.clone());
        let gone = w.prunable.is_some();
        let text = w.path.display().to_string();
        let full = w.path.clone();
        menu.item(
            act(
                s::WT_SWITCH.get(),
                Box::new(move |t, win, cx| {
                    t.open_worktree(p1.clone(), super::tools::Target::Here, win, cx)
                }),
            )
            .disabled(current || gone || w.bare),
        )
        .item({
            let p = w.path.clone();
            act(
                s::WT_NEW_TAB.get(),
                Box::new(move |t, win, cx| {
                    t.open_worktree(p.clone(), super::tools::Target::NewTab, win, cx)
                }),
            )
            .disabled(current || gone || w.bare)
        })
        .item({
            let p4 = w.path.clone();
            act(
                s::WT_NEW_WINDOW.get(),
                Box::new(move |t, win, cx| {
                    t.open_repo_in(p4.clone(), super::tools::Target::NewWindow, win, cx)
                }),
            )
            .disabled(current || gone || w.bare)
        })
        .item(
            crate::ui::menus::item(s::WT_OPEN_FOLDER)
                .disabled(gone)
                .on_click(move |_, _, _| {
                    if let Err(e) = crate::git::ops::open_with_os(&full) {
                        tracing::warn!("could not open {}: {e}", full.display());
                    }
                }),
        )
        .item(
            crate::ui::menus::item(s::WT_COPY_PATH).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
            }),
        )
        .separator()
        .item(if w.locked.is_some() {
            act(
                s::WT_UNLOCK.get(),
                Box::new(move |t, w, cx| t.unlock_worktree(p2.clone(), w, cx)),
            )
            .disabled(main)
        } else {
            act(
                s::WT_LOCK.get(),
                Box::new(move |t, w, cx| t.lock_worktree(p3.clone(), w, cx)),
            )
            .disabled(main)
        })
        .item(
            act(
                s::WT_REMOVE.get(),
                Box::new(move |t, w, cx| t.remove_worktree(w5.clone(), w, cx)),
            )
            .disabled(main || current || w.locked.is_some()),
        )
        .item(
            act(
                s::WT_PRUNE.get(),
                Box::new(move |t, w, cx| t.prune_worktrees(w, cx)),
            )
            .disabled(!gone),
        )
    }
}

/// Above this many commits a submodule's summary scrolls.
const SUB_LIST_ROWS: usize = 8;
