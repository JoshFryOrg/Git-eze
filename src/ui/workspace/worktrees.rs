//! Worktrees, submodules, Git LFS and bare repositories: the WORKTREES and SUBMODULES sections of
//! the left panel with their menus, "Create worktree from here…", switching the window to another
//! worktree, the LFS banner and file-menu items, the submodule and LFS views above a diff, and the
//! repository settings page (LFS storage, prune, locks). Writes go through `run_write` /
//! `run_long`, reads through `read_extras` on every refresh.

use gpui_kit::component::WindowExt as _;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::{Disableable as _, Sizable as _};

use super::branches::error_text;
use super::*;
use crate::app::repo_view::{JoshState, LfsState};
use crate::git::lfs::{self, Pointer};
use crate::git::submodule::{SubState, Submodule, Summary};
use crate::git::worktree::{self, Start, Worktree};
use crate::ui::zoom::px;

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

pub(super) fn read_extras(repo: &Repo, status: &crate::git::status::Status) -> Extras {
    let worktrees = repo.worktrees().unwrap_or_default();
    let changes = worktrees
        .iter()
        .filter(|w| !w.bare && w.prunable.is_none() && !worktree::same_path(&w.path, &repo.root))
        .take(MAX_WORKTREE_STATUS)
        .filter_map(|w| Some((w.path.clone(), repo.worktree_changes(&w.path).ok()?)))
        .collect();
    let mut submodules = repo.submodules().unwrap_or_default();
    for s in &mut submodules {
        s.dirty = status.dirty_submodules.contains(&s.path);
    }
    let attrs = std::fs::read_to_string(repo.root.join(".gitattributes")).unwrap_or_default();
    let patterns = lfs::tracked_patterns(&attrs);
    let mut l = LfsState {
        used: !patterns.is_empty(),
        patterns,
        ..Default::default()
    };
    if l.used && !repo.bare {
        l.version = repo.lfs_version();
        if l.version.is_some() {
            l.ready = repo.lfs_filter_ready();
            l.files = repo
                .lfs_files()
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

/// The repository settings page, shown in place of the graph.
#[derive(Default)]
pub(super) struct RepoPage {
    /// Bytes in the local LFS store, once measured.
    store_bytes: Option<u64>,
    /// `josh --version`, read when the page opens.
    josh_version: Option<String>,
    /// GitHub accounts across gh config folders, once read (phase 13d).
    pub(super) accounts: Option<Vec<crate::github::accounts::Account>>,
    /// This repository's local sign-in and identity settings, once read.
    pub(super) signin: Option<crate::git::credentials::LocalSignin>,
    /// The "Use a different sign-in for this repository" part is open.
    pub(super) signin_open: bool,
    /// The command to run by hand when no terminal could be opened.
    pub(super) login_hint: Option<String>,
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
    /// An image file: its old and new copies side by side (`None` while loading or for a side
    /// that does not exist).
    Image {
        old: Option<Result<PathBuf, String>>,
        new: Option<Result<PathBuf, String>>,
        loaded: bool,
    },
}

/// The file path a patch source is about.
pub(super) fn source_path(source: &PatchSource) -> String {
    source.path().to_string()
}

impl Workspace {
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
                    format!("{} ({})", s::WORKTREES, state.worktrees.len()),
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
                    gpui_kit::assets::IconName::Package,
                    format!("{} ({})", s::SUBMODULES, state.submodules.len()),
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
        let mut tip = w.path.display().to_string();
        if current {
            tip.push_str(&format!("\n{}", s::WT_CURRENT));
        }
        match changes {
            Some(0) => tip.push_str(&format!("\n{}", s::WT_CLEAN)),
            Some(n) => tip.push_str(&format!("\n{n} {}", s::WT_CHANGES)),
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
            .items_center()
            .gap_1()
            .px_2()
            .rounded_sm()
            .cursor_pointer()
            .hover(|d| d.bg(theme.list_hover))
            .when(current, |d| d.font_weight(FontWeight::BOLD))
            .when(w.prunable.is_some(), |d| {
                d.text_color(theme.muted_foreground)
            })
            .child(
                gpui_kit::component::Icon::new(crate::ui::icons::WORKTREE)
                    .xsmall()
                    .text_color(if current {
                        theme.primary
                    } else {
                        theme.muted_foreground
                    }),
            )
            .child(
                crate::ui::labels::clip_with_tip(("wt-name", ix), w.name(), tip.clone())
                    .flex_shrink(1.),
            )
            .child(
                crate::ui::labels::clip_with_tip(("wt-branch", ix), branch, tip)
                    .flex_1()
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
                    gpui_kit::component::Icon::new(gpui_kit::assets::IconName::Lock)
                        .xsmall()
                        .text_color(theme.muted_foreground),
                )
            })
            .when(w.prunable.is_some(), |d| {
                d.child(
                    gpui_kit::component::Icon::new(gpui_kit::assets::IconName::TriangleAlert)
                        .xsmall()
                        .text_color(theme.warning),
                )
            })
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
                PopupMenuItem::new(s::SUB_OPEN)
                    .disabled(!initialised)
                    .on_click(move |_, _, cx| {
                        let _ = w1.update(cx, |this, cx| this.open_submodule(&p1, cx));
                    }),
            )
            .item(PopupMenuItem::new(s::SUB_UPDATE).on_click(move |_, w, cx| {
                let _ = w2.update(cx, |this, cx| {
                    this.update_submodules(Some(p2.clone()), w, cx)
                });
            }))
            .item(
                PopupMenuItem::new(s::SUB_UPDATE_ALL).on_click(move |_, w, cx| {
                    let _ = w3.update(cx, |this, cx| this.update_submodules(None, w, cx));
                }),
            )
            .separator()
            .item(
                PopupMenuItem::new(s::WT_COPY_PATH).on_click(move |_, _, cx| {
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
            .rounded_sm()
            .cursor_pointer()
            .hover(|d| d.bg(theme.list_hover))
            .child(
                gpui_kit::component::Icon::new(gpui_kit::assets::IconName::Package)
                    .xsmall()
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

    // ---- Worktree actions ----------------------------------------------------------------

    /// Shows another worktree of the same repository in this window. Per-window views tied to
    /// the old one (history, blame, a diff, the editors) are closed by `open`.
    pub(super) fn switch_to_worktree(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.close_diff(cx);
        self.rebase = None;
        self.conflict = None;
        self.repo_page = None;
        self.open(path, cx);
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
        window.open_alert_dialog(cx, move |alert, _, _| {
            let choice = |id: &'static str, label: &'static str, target: Target| {
                let (weak, path) = (weak.clone(), path.clone());
                Button::new(id).label(label).on_click(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.open_worktree(path.clone(), target, window, cx)
                    });
                    window.close_dialog(cx);
                })
            };
            alert
                .title(s::WT_CREATED_TITLE)
                .description(path.display().to_string())
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(choice("wt-open-here", s::WT_OPEN_HERE, Target::Here).primary())
                        .child(choice("wt-open-tab", s::WT_NEW_TAB, Target::NewTab))
                        .child(choice(
                            "wt-open-window",
                            s::WT_NEW_WINDOW,
                            Target::NewWindow,
                        )),
                )
                .ok_text(s::WT_NOT_NOW)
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
        self.run_long(s::SUB_UPDATING, window, cx, move |r, p| {
            r.update_submodules(path.as_deref(), p)
        });
    }

    fn lock_worktree(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt(
            window,
            cx,
            s::WT_LOCK_TITLE,
            vec![(s::WT_LOCK_REASON, String::new())],
            s::WT_LOCK_OK,
            move |this, v, window, cx| {
                let (path, reason) = (path.clone(), v[0].clone());
                this.run_write(
                    window,
                    cx,
                    move |r| r.lock_worktree(&path, &reason).map_err(|e| error_text(&e)),
                    |_, _, _| {},
                );
            },
        );
    }

    fn unlock_worktree(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.run_write(
            window,
            cx,
            move |r| r.unlock_worktree(&path).map_err(|e| error_text(&e)),
            |_, _, _| {},
        );
    }

    fn prune_worktrees(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_write(
            window,
            cx,
            |r| r.prune_worktrees().map_err(|e| error_text(&e)),
            |_, _, _| {},
        );
    }

    /// Remove, confirmed; when git refuses because of changes, a second confirm forces it.
    fn remove_worktree(&mut self, w: Worktree, window: &mut Window, cx: &mut Context<Self>) {
        let branch = w.branch.clone().unwrap_or_else(|| s::WT_DETACHED.into());
        let desc = format!("{}\n{}\n{branch}", w.path.display(), s::WT_REMOVE_BODY);
        self.confirm(
            window,
            cx,
            s::WT_REMOVE_TITLE,
            desc,
            s::WT_REMOVE_OK,
            move |this, window, cx| {
                let path = w.path.clone();
                this.run_write_with(
                    window,
                    cx,
                    move |r| match r.remove_worktree(&path, false) {
                        Ok(()) => Ok(false),
                        Err(e) if worktree::is_dirty_error(&e) => Ok(true),
                        Err(e) => Err(error_text(&e)),
                    },
                    {
                        let path = w.path.clone();
                        move |this, dirty: bool, window, cx| {
                            if !dirty {
                                return;
                            }
                            let path = path.clone();
                            this.confirm(
                                window,
                                cx,
                                s::WT_FORCE_TITLE,
                                format!("{} {}", path.display(), s::WT_FORCE_BODY),
                                s::WT_FORCE_OK,
                                move |this, window, cx| {
                                    let path = path.clone();
                                    this.run_write(
                                        window,
                                        cx,
                                        move |r| {
                                            r.remove_worktree(&path, true)
                                                .map_err(|e| error_text(&e))
                                        },
                                        |_, _, _| {},
                                    );
                                },
                            );
                        }
                    },
                );
            },
        );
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
                let mut fields = vec![(s::WT_CREATE_FOLDER, suggested.clone())];
                fields.push(match (&branch, held) {
                    (Some(_), false) => (s::WT_CREATE_BRANCH, String::new()),
                    _ => (s::WT_CREATE_NEW_BRANCH, String::new()),
                });
                let (at, branch, parent) = (at.clone(), branch.clone(), parent.clone());
                this.prompt(
                    window,
                    cx,
                    s::WT_CREATE_TITLE,
                    fields,
                    s::WT_CREATE_OK,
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
                        this.run_write(
                            window,
                            cx,
                            move |r| {
                                if let Start::NewBranch { name, .. } = &start {
                                    r.check_branch_name(name).map_err(|e| error_text(&e))?;
                                }
                                r.add_worktree(&path, &start).map_err(|e| error_text(&e))
                            },
                            move |this, w, cx| this.offer_open_worktree(open.clone(), w, cx),
                        );
                    },
                );
            });
        })
        .detach();
    }

    /// Before checking out a branch: when another worktree holds it, explain and offer to
    /// switch there. Returns true when it handled the checkout.
    pub(super) fn explain_held_branch(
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
        let path = w.path.clone();
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::WT_HELD_TITLE, s::WT_HELD_OK),
            format!("{} {}", s::WT_HELD_BODY, w.path.display()),
            move |this, w, cx| this.open_worktree(path.clone(), super::tools::Target::Here, w, cx),
        );
        true
    }

    // ---- LFS -----------------------------------------------------------------------------

    /// The banner when the repository uses LFS and git-lfs is missing or not set up.
    pub(super) fn render_lfs_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref()?;
        if state.repo.bare {
            return Some(
                div()
                    .px_3()
                    .py_1()
                    .bg(theme.info.opacity(0.15))
                    .child(s::BARE_BANNER)
                    .into_any_element(),
            );
        }
        let l = &state.lfs;
        if !l.used || (l.version.is_some() && l.ready) {
            return None;
        }
        let missing = l.version.is_none();
        Some(
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py_1()
                .bg(theme.warning.opacity(0.15))
                .child(div().flex_1().min_w_0().child(if missing {
                    s::LFS_MISSING
                } else {
                    s::LFS_NOT_SET_UP
                }))
                .when(!missing, |d| {
                    d.child(crate::ui::toolbar::pointer(
                        Button::new("lfs-install")
                            .small()
                            .label(s::LFS_SET_UP)
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.run_write(
                                    w,
                                    cx,
                                    |r| r.lfs_install().map_err(|e| error_text(&e)),
                                    |_, _, _| {},
                                );
                            }))
                            .map(crate::ui::size::small),
                        !(self.busy),
                    ))
                })
                .into_any_element(),
        )
    }

    /// The LFS items of a working-tree file's menu (track the file or its type, stop tracking,
    /// lock / unlock), as a builder the menu calls each time it opens.
    pub(super) fn lfs_file_items(
        &self,
        path: &str,
        cx: &mut Context<Self>,
    ) -> impl Fn(PopupMenu) -> PopupMenu + 'static + use<> {
        let mut plan: Vec<LfsItem> = Vec::new();
        if let Some(state) = self.repo.as_ref()
            && !state.repo.bare
            && state.lfs.version.is_some()
        {
            let file_pat = lfs::file_pattern(path);
            let ext_pat = lfs::extension_pattern(path);
            let tracked: Vec<String> = state
                .lfs
                .patterns
                .iter()
                .filter(|p| **p == file_pat || Some(*p) == ext_pat.as_ref())
                .cloned()
                .collect();
            if tracked.is_empty() {
                plan.push(LfsItem::Track(s::LFS_TRACK_FILE, file_pat));
                if let Some(e) = ext_pat {
                    plan.push(LfsItem::Track(s::LFS_TRACK_EXT, e));
                }
            } else {
                plan.extend(tracked.into_iter().map(LfsItem::Untrack));
            }
            if state.lfs.files.contains(path) {
                let lock = state
                    .lfs
                    .locks
                    .as_ref()
                    .and_then(|l| l.as_ref().ok())
                    .and_then(|l| l.get(path).cloned());
                let p = path.to_string();
                plan.push(match lock {
                    None => LfsItem::Lock(p),
                    Some(l) if l.ours => LfsItem::Unlock(p),
                    Some(l) => LfsItem::Break(p, l.owner),
                });
            }
        }
        let weak = cx.entity().downgrade();
        move |mut menu: PopupMenu| {
            if plan.is_empty() {
                return menu;
            }
            for it in &plan {
                let (weak, it) = (weak.clone(), it.clone());
                let label = match &it {
                    LfsItem::Track(l, _) => *l,
                    LfsItem::Untrack(_) => s::LFS_UNTRACK,
                    LfsItem::Lock(_) => s::LFS_LOCK,
                    LfsItem::Unlock(_) => s::LFS_UNLOCK,
                    LfsItem::Break(..) => s::LFS_FORCE_UNLOCK,
                };
                menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    let it = it.clone();
                    let _ = weak.update(cx, |this, cx| this.run_lfs_item(it, window, cx));
                }));
            }
            menu.separator()
        }
    }

    fn run_lfs_item(&mut self, it: LfsItem, window: &mut Window, cx: &mut Context<Self>) {
        let reread =
            |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| this.read_lfs_locks(cx);
        match it {
            LfsItem::Break(p, owner) => self.confirm(
                window,
                cx,
                s::LFS_FORCE_UNLOCK_TITLE,
                format!("{p} {} {owner}", s::LFS_FORCE_UNLOCK_BODY),
                s::LFS_FORCE_UNLOCK,
                move |this, window, cx| {
                    let p = p.clone();
                    this.run_write(
                        window,
                        cx,
                        move |r| r.lfs_unlock(&p, true).map_err(|e| error_text(&e)),
                        reread,
                    );
                },
            ),
            other => self.run_write(
                window,
                cx,
                move |r| {
                    match &other {
                        LfsItem::Track(_, p) => r.lfs_track(p),
                        LfsItem::Untrack(p) => r.lfs_untrack(p),
                        LfsItem::Lock(p) => r.lfs_lock(p),
                        LfsItem::Unlock(p) => r.lfs_unlock(p, false),
                        LfsItem::Break(..) => Ok(()),
                    }
                    .map_err(|e| error_text(&e))
                },
                reread,
            ),
        }
    }

    /// Reads locks from the LFS server (network, through git-lfs): on request only.
    pub(super) fn read_lfs_locks(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if !state.lfs.used || state.lfs.version.is_none() {
            return;
        }
        let repo = state.repo.clone();
        let root = repo.root.clone();
        cx.spawn(async move |this, cx| {
            let locks = cx.background_spawn(async move { repo.lfs_locks() }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.repo.as_mut()
                    && state.repo.root == root
                {
                    state.lfs.locks = Some(
                        locks
                            .map(|l| l.into_iter().map(|l| (l.path.clone(), l)).collect())
                            .map_err(|e| error_text(&e)),
                    );
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The small marks after a file name: LFS, and who holds its lock.
    pub(super) fn lfs_marks(
        &self,
        path: &str,
        key: usize,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let Some(state) = self.repo.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if state.lfs.files.contains(path) {
            out.push(
                div()
                    .id(SharedString::from(format!("lfs-{key}-{path}")))
                    .flex_none()
                    .px_1()
                    .rounded_sm()
                    .text_xs()
                    .border_1()
                    .border_color(theme.muted_foreground)
                    .text_color(theme.muted_foreground)
                    .child(s::LFS_BADGE)
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(s::LFS_BADGE_TIP)
                            .build(window, cx)
                    })
                    .into_any_element(),
            );
        }
        if let Some(Ok(locks)) = &state.lfs.locks
            && let Some(l) = locks.get(path)
        {
            let tip = if l.ours {
                s::LFS_LOCKED_BY_YOU.to_string()
            } else {
                format!("{} {}", s::LFS_LOCKED_BY, l.owner)
            };
            out.push(
                div()
                    .id(SharedString::from(format!("lock-{key}-{path}")))
                    .flex_none()
                    .child(
                        gpui_kit::component::Icon::new(gpui_kit::assets::IconName::Lock)
                            .xsmall()
                            .text_color(if l.ours {
                                theme.muted_foreground
                            } else {
                                theme.warning
                            }),
                    )
                    .tooltip(move |window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                    })
                    .into_any_element(),
            );
        }
        out
    }

    // ---- Above a diff ----------------------------------------------------------------------

    /// After a patch loads: a submodule change gets its commit summary, an LFS pointer change
    /// its sizes and (for an image) the real content.
    pub(super) fn load_diff_extra(
        &mut self,
        source: &PatchSource,
        text: &str,
        cx: &mut Context<Self>,
    ) {
        self.diff_extra = None;
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        let path = source_path(source);
        let wanted = source.clone();
        if let Some((old, new)) = crate::git::submodule::subproject_change(text) {
            self.diff_extra = Some(DiffExtra::Submodule {
                path: path.clone(),
                summary: None,
            });
            cx.spawn(async move |this, cx| {
                let summary = cx
                    .background_spawn(async move {
                        repo.submodule_summary(&path, old.as_deref(), new.as_deref())
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.diff_open.as_ref() == Some(&wanted)
                        && let Some(DiffExtra::Submodule { summary: s, .. }) =
                            this.diff_extra.as_mut()
                    {
                        *s = Some(summary);
                        cx.notify();
                    }
                });
            })
            .detach();
            return;
        }
        let Some((old, new)) = lfs::pointer_change(text) else {
            if lfs::is_image(&path) {
                self.load_image_diff(source, cx);
            }
            return;
        };
        let want_preview = lfs::is_image(&path) && new.is_some();
        let oid = new.as_ref().map(|p| p.oid.clone()).unwrap_or_default();
        self.diff_extra = Some(DiffExtra::Lfs {
            old,
            new,
            preview: None,
        });
        if !want_preview {
            return;
        }
        let src = source.clone();
        cx.spawn(async move |this, cx| {
            let preview = cx
                .background_spawn(async move { lfs_preview(&repo, &src, &path, &oid) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.diff_open.as_ref() == Some(&wanted)
                    && let Some(DiffExtra::Lfs { preview: p, .. }) = this.diff_extra.as_mut()
                {
                    *p = Some(preview);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Reads both copies of an image off the UI thread for the side-by-side view.
    fn load_image_diff(&mut self, source: &PatchSource, cx: &mut Context<Self>) {
        let (Some(state), Some(cache)) = (self.repo.as_ref(), crate::app::settings::cache_dir())
        else {
            return;
        };
        let repo = state.repo.clone();
        let (old_side, new_side) = super::tools::image_sides(source);
        let (path, old_path) = match source {
            PatchSource::Commit { file, .. }
            | PatchSource::Range { file, .. }
            | PatchSource::Between { file, .. } => (
                file.path.clone(),
                file.old_path.clone().unwrap_or_else(|| file.path.clone()),
            ),
            other => (source_path(other), source_path(other)),
        };
        let dir = cache.join("image-diff");
        self.diff_extra = Some(DiffExtra::Image {
            old: None,
            new: None,
            loaded: false,
        });
        let wanted = source.clone();
        cx.spawn(async move |this, cx| {
            let (old, new) = cx
                .background_spawn(async move {
                    let load = |side: Option<super::tools::ImageSide>, p: &str| {
                        side.map(|s| super::tools::load_image_side(&repo, &s, p, &dir))
                    };
                    (load(old_side, &old_path), load(new_side, &path))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.diff_open.as_ref() == Some(&wanted) {
                    this.diff_extra = Some(DiffExtra::Image {
                        old,
                        new,
                        loaded: true,
                    });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The submodule summary or LFS view; `true` in the second value hides the pointer text.
    pub(super) fn render_diff_extra(&self, cx: &mut Context<Self>) -> Option<(AnyElement, bool)> {
        let theme = cx.theme().clone();
        let short = |id: &str| id[..id.len().min(8)].to_string();
        match self.diff_extra.as_ref()? {
            DiffExtra::Submodule { path, summary } => {
                let mut col = div()
                    .id("sub-summary")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .max_h(px(220.))
                    .overflow_y_scrollbar()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{} {path}", s::SUB_CHANGE)),
                    );
                match summary {
                    None => {}
                    Some(Summary::Added(id)) => {
                        col = col.child(format!("{} {}", s::SUB_ADDED, short(id)))
                    }
                    Some(Summary::Removed(id)) => {
                        col = col.child(format!("{} {})", s::SUB_REMOVED, short(id)))
                    }
                    Some(Summary::Unavailable) => {
                        col = col.child(
                            div()
                                .text_color(theme.muted_foreground)
                                .child(s::SUB_UNAVAILABLE),
                        )
                    }
                    Some(Summary::Commits(c)) if c.is_empty() => {
                        col = col.child(
                            div()
                                .text_color(theme.muted_foreground)
                                .child(s::SUB_NO_COMMITS),
                        )
                    }
                    Some(Summary::Commits(c)) => {
                        for (i, sc) in c.iter().enumerate() {
                            let text = if sc.added {
                                format!("+ {} {}", short(&sc.id), sc.subject)
                            } else {
                                format!("− {} {} ({})", short(&sc.id), sc.subject, s::SUB_BACKWARDS)
                            };
                            col = col.child(
                                div()
                                    .flex()
                                    .text_color(if sc.added {
                                        theme.success
                                    } else {
                                        theme.danger
                                    })
                                    .child(
                                        crate::ui::labels::clip(("sub-commit", i), text).flex_1(),
                                    ),
                            );
                        }
                    }
                }
                Some((col.into_any_element(), false))
            }
            DiffExtra::Image { old, new, loaded } => {
                let side = |label: &'static str, p: &Option<Result<PathBuf, String>>| {
                    let body = match p {
                        Some(Ok(p)) => img(p.clone())
                            .max_w_full()
                            .max_h(px(420.))
                            .object_fit(ObjectFit::Contain)
                            .into_any_element(),
                        Some(Err(e)) => div()
                            .text_color(theme.muted_foreground)
                            .child(e.clone())
                            .into_any_element(),
                        None if *loaded => div()
                            .text_color(theme.muted_foreground)
                            .child(s::IMAGE_NONE)
                            .into_any_element(),
                        None => div().child(s::LOADING).into_any_element(),
                    };
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.muted_foreground)
                                .child(label),
                        )
                        .child(body)
                };
                let row = div()
                    .flex()
                    .gap_3()
                    .p_3()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(side(s::IMAGE_BEFORE, old))
                    .child(side(s::IMAGE_AFTER, new));
                Some((row.into_any_element(), false))
            }
            DiffExtra::Lfs { old, new, preview } => {
                let size = |p: &Option<Pointer>| {
                    p.as_ref()
                        .map_or("-".to_string(), |p| lfs::human_size(p.size))
                };
                let mut col = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .px_1()
                                    .rounded_sm()
                                    .text_xs()
                                    .border_1()
                                    .border_color(theme.muted_foreground)
                                    .child(s::LFS_BADGE),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(s::LFS_POINTER),
                            ),
                    )
                    .child(format!(
                        "{}: {}    {}: {}",
                        s::LFS_SIZE_OLD,
                        size(old),
                        s::LFS_SIZE_NEW,
                        size(new)
                    ));
                match preview {
                    Some(Ok(p)) => {
                        col = col.child(
                            img(p.clone())
                                .max_w_full()
                                .max_h(px(420.))
                                .object_fit(ObjectFit::Contain),
                        )
                    }
                    Some(Err(e)) => {
                        col = col.child(
                            div()
                                .text_color(theme.muted_foreground)
                                .child(format!("{} {e}", s::LFS_NOT_DOWNLOADED)),
                        )
                    }
                    None => {}
                }
                Some((col.into_any_element(), true))
            }
        }
    }

    // ---- Repository settings page ----------------------------------------------------------

    pub(super) fn repo_page_josh_version(&self) -> Option<String> {
        self.repo_page.as_ref()?.josh_version.clone()
    }

    pub(super) fn open_repo_page(&mut self, cx: &mut Context<Self>) {
        self.close_diff(cx);
        self.explore = None;
        self.pr_view = None;
        self.repo_page = Some(RepoPage::default());
        self.read_lfs_locks(cx);
        self.read_accounts(cx);
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if let Some(program) = state.josh.program.clone() {
            let log = state.repo.git.log.clone();
            cx.spawn(async move |this, cx| {
                let v = cx
                    .background_spawn(
                        async move { crate::josh::Josh::new(program, log).version().ok() },
                    )
                    .await;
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
            let bytes = cx
                .background_spawn(async move {
                    repo.lfs_store().map(|p| lfs::folder_size(&p)).unwrap_or(0)
                })
                .await;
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

    pub(super) fn render_repo_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let page = self.repo_page.as_ref().expect("page open");
        let l = &state.lfs;
        let section = |t: &'static str| {
            div()
                .pt_3()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(t)
        };
        let row = |id: &'static str, k: &'static str, v: String| {
            div()
                .flex()
                .gap_2()
                .child(div().w(px(220.)).flex_none().child(k))
                .child(clip(id, v).flex_1())
        };
        let mut col = div()
            .id("repo-page")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scrollbar()
            .p_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        clip(
                            "rs-title",
                            format!("{}: {}", s::REPO_SETTINGS, state.repo.name()),
                        )
                        .flex_1(),
                    )
                    .child(crate::ui::toolbar::pointer(
                        Button::new("rs-close")
                            .label(s::CLOSE)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.repo_page = None;
                                cx.notify();
                            }))
                            .map(crate::ui::size::regular),
                        true,
                    )),
            )
            .child(row("rs-path", "", state.repo.root.display().to_string()))
            .when(state.repo.bare, |d| {
                d.child(row("rs-bare", s::RS_BARE, s::BARE_NO_WORK_TREE.into()))
            })
            .child(section(s::RS_LFS));
        if !l.used {
            col = col.child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::RS_LFS_NONE),
            );
        } else {
            col = col
                .child(row(
                    "rs-lfs-v",
                    s::RS_LFS_VERSION,
                    l.version.clone().unwrap_or_else(|| s::LFS_MISSING.into()),
                ))
                .child(row("rs-lfs-n", s::RS_LFS_FILES, l.files.len().to_string()))
                .child(row(
                    "rs-lfs-store",
                    s::RS_LFS_STORE,
                    page.store_bytes.map_or("…".into(), lfs::human_size),
                ))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .pt_1()
                        .child(crate::ui::toolbar::pointer(
                            Button::new("rs-lfs-pull")
                                .small()
                                .label(s::RS_LFS_PULL)
                                .disabled(self.busy || l.version.is_none() || state.repo.bare)
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.run_long(s::LFS_DOWNLOADING, w, cx, |r, p| r.lfs_pull(p))
                                }))
                                .map(crate::ui::size::small),
                            !(self.busy || l.version.is_none() || state.repo.bare),
                        ))
                        .child(crate::ui::toolbar::pointer(
                            Button::new("rs-lfs-prune")
                                .small()
                                .danger()
                                .label(s::RS_LFS_PRUNE)
                                .disabled(self.busy || l.version.is_none())
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.confirm(
                                        w,
                                        cx,
                                        s::RS_LFS_PRUNE_TITLE,
                                        s::RS_LFS_PRUNE_BODY.into(),
                                        s::RS_LFS_PRUNE,
                                        |this, w, cx| {
                                            this.run_write(
                                                w,
                                                cx,
                                                |r| r.lfs_prune().map_err(|e| error_text(&e)),
                                                |this, _, cx| this.open_repo_page(cx),
                                            )
                                        },
                                    )
                                }))
                                .map(crate::ui::size::small),
                            !(self.busy || l.version.is_none()),
                        )),
                )
                .child(section(s::RS_LOCKS))
                .child(crate::ui::toolbar::pointer(
                    Button::new("rs-locks")
                        .small()
                        .label(s::RS_LOCKS_LOAD)
                        .on_click(cx.listener(|this, _, _, cx| this.read_lfs_locks(cx)))
                        .map(crate::ui::size::small),
                    true,
                ));
            match &l.locks {
                None => {}
                Some(Err(e)) => {
                    col = col.child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(format!("{} {e}", s::RS_LOCKS_ERROR)),
                    )
                }
                Some(Ok(m)) if m.is_empty() => {
                    col = col.child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(s::RS_LOCKS_NONE),
                    )
                }
                Some(Ok(m)) => {
                    let mut locks: Vec<_> = m.values().cloned().collect();
                    locks.sort_by(|a, b| a.path.cmp(&b.path));
                    for (i, lk) in locks.into_iter().enumerate() {
                        let who = if lk.ours {
                            s::LFS_LOCKED_BY_YOU.to_string()
                        } else {
                            format!("{} {}", s::LFS_LOCKED_BY, lk.owner)
                        };
                        col = col.child(
                            div()
                                .flex()
                                .gap_2()
                                .child(clip(("rs-lock", i), lk.path.clone()).flex_1())
                                .child(clip(("rs-lock-who", i), who).w(px(200.)).flex_none()),
                        );
                    }
                }
            }
        }
        col = col.child(self.render_accounts_section(cx));
        col = col.child(self.render_josh_section(cx));
        col = col.child(section(s::RS_WORKTREES));
        for (i, w) in state.worktrees.iter().enumerate() {
            col = col.child(clip(
                ("rs-wt", i),
                format!(
                    "{}  ({})",
                    w.path.display(),
                    w.branch.clone().unwrap_or_else(|| s::WT_DETACHED.into())
                ),
            ));
        }
        col.into_any_element()
    }
}

/// The real bytes of an LFS image for the preview, written into the cache folder by content id.
fn lfs_preview(
    repo: &Repo,
    source: &PatchSource,
    path: &str,
    oid: &str,
) -> Result<PathBuf, String> {
    let bytes = match source {
        PatchSource::Commit { id, .. } => repo.lfs_content(id, path).map_err(|e| error_text(&e))?,
        PatchSource::Unstaged { .. }
        | PatchSource::Untracked { .. }
        | PatchSource::Compare { .. } => {
            std::fs::read(repo.root.join(path)).map_err(|e| e.to_string())?
        }
        PatchSource::Staged { .. } => repo.lfs_content("", path).map_err(|e| error_text(&e))?,
        PatchSource::Range { .. } | PatchSource::Between { .. } | PatchSource::Blob { .. } => {
            return Err(String::new());
        }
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
type WsAction = Box<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// The right-click menu of a worktree row.
fn worktree_menu(
    weak: WeakEntity<Workspace>,
    w: Worktree,
    current: bool,
    main: bool,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, _, _| {
        let act = |label: &'static str, f: WsAction| {
            let weak = weak.clone();
            let f = std::rc::Rc::new(f);
            PopupMenuItem::new(label)
                .icon(crate::ui::icons::WORKTREE)
                .on_click(move |_, window, cx| {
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
                s::WT_SWITCH,
                Box::new(move |t, win, cx| {
                    t.open_worktree(p1.clone(), super::tools::Target::Here, win, cx)
                }),
            )
            .disabled(current || gone || w.bare),
        )
        .item({
            let p = w.path.clone();
            act(
                s::WT_NEW_TAB,
                Box::new(move |t, win, cx| {
                    t.open_worktree(p.clone(), super::tools::Target::NewTab, win, cx)
                }),
            )
            .disabled(current || gone || w.bare)
        })
        .item({
            let p4 = w.path.clone();
            act(
                s::WT_NEW_WINDOW,
                Box::new(move |t, win, cx| {
                    t.open_repo_in(p4.clone(), super::tools::Target::NewWindow, win, cx)
                }),
            )
            .disabled(current || gone || w.bare)
        })
        .item(
            PopupMenuItem::new(s::WT_OPEN_FOLDER)
                .disabled(gone)
                .on_click(move |_, _, _| {
                    if let Err(e) = crate::git::ops::open_with_os(&full) {
                        tracing::warn!("could not open {}: {e}", full.display());
                    }
                }),
        )
        .item(
            PopupMenuItem::new(s::WT_COPY_PATH).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
            }),
        )
        .separator()
        .item(if w.locked.is_some() {
            act(
                s::WT_UNLOCK,
                Box::new(move |t, w, cx| t.unlock_worktree(p2.clone(), w, cx)),
            )
            .disabled(main)
        } else {
            act(
                s::WT_LOCK,
                Box::new(move |t, w, cx| t.lock_worktree(p3.clone(), w, cx)),
            )
            .disabled(main)
        })
        .item(
            act(
                s::WT_REMOVE,
                Box::new(move |t, w, cx| t.remove_worktree(w5.clone(), w, cx)),
            )
            .disabled(main || current || w.locked.is_some()),
        )
        .item(
            act(
                s::WT_PRUNE,
                Box::new(move |t, w, cx| t.prune_worktrees(w, cx)),
            )
            .disabled(!gone),
        )
    }
}
