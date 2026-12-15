//! Folder views with josh (phase 12b): the folder menu in file trees ("Open folder as its own
//! repo", "Folder history", "Split folder into a new repo…"), the FOLDER VIEWS section of the
//! repository settings page (combined views, the list of views, "Clear josh data"), and the
//! banner of a tab that shows a view (Update, Write back). The work is in `crate::josh`; every
//! call runs off the UI thread through `run_write_with`. With no josh program the items are
//! greyed out with "Install josh" (the phase 13c installer, `josh::request_install`).

use std::path::{Path, PathBuf};

use gpui_kit::component::{Disableable as _, Sizable as _};

use super::branches::error_text;
use super::tools::Target;
use super::*;
use crate::josh::{self, FilterError, Josh, Sync, View, WriteBack};
use crate::ui::zoom::px;

/// Splits "frontend, backend/api" into folders.
fn folder_list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .map(str::to_string)
        .collect()
}

fn filter_message(e: &FilterError) -> String {
    match e {
        FilterError::Empty => format!("{} -", s::JOSH_BAD_FOLDER),
        FilterError::Outside(f) => format!("{} {f}", s::JOSH_BAD_FOLDER),
        FilterError::Unsupported(f) => format!("{} {f}", s::JOSH_UNSUPPORTED),
    }
}

impl Workspace {
    /// The josh program, the views folder and the branch a new view follows, or why not.
    fn josh_ready(&self) -> Result<(PathBuf, PathBuf, String), String> {
        let state = self.repo.as_ref().ok_or_else(String::new)?;
        let program = state
            .josh
            .program
            .clone()
            .ok_or(s::JOSH_NEEDED.to_string())?;
        let root = josh::views_root().ok_or(s::JOSH_NEEDED.to_string())?;
        let branch = state
            .status
            .as_ref()
            .and_then(|st| st.branch.head.clone())
            .ok_or(s::JOSH_NO_BRANCH.to_string())?;
        Ok((program, root, branch))
    }

    /// "Install josh": the Updates page's installer, after a confirm.
    pub(super) fn install_josh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_install_josh(None, window, cx);
    }

    /// Makes (or updates) the view of `folders` and opens it in a new tab.
    pub(super) fn open_folder_view(
        &mut self,
        folders: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (program, root, branch) = match self.josh_ready() {
            Ok(r) => r,
            Err(e) => {
                self.op_error = Some(e);
                cx.notify();
                return;
            }
        };
        let source = self
            .repo
            .as_ref()
            .map(|s| s.repo.root.clone())
            .unwrap_or_default();
        if let Err(e) = View::new(&root, &source, &branch, &folders) {
            self.op_error = Some(filter_message(&e));
            cx.notify();
            return;
        }
        self.op_notice = Some(s::JOSH_OPENING.to_string());
        self.run_write_with(
            window,
            cx,
            move |r| {
                let josh = Josh::new(program, r.git.log.clone());
                josh.open_view(r, &root, &branch, &folders)
                    .map_err(|e| error_text(&e))
            },
            |this, (view, sync): (View, Sync), w, cx| {
                this.op_notice = sync_notice(sync, &view.branch);
                this.open_repo_in(view.work(), Target::NewTab, w, cx);
                this.refresh_soon(cx);
            },
        );
    }

    /// "Open several folders as one repo…": asks for the folders.
    pub(super) fn prompt_combined_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt(
            window,
            cx,
            s::JOSH_COMBINED_TITLE,
            vec![(s::JOSH_FOLDERS, String::new())],
            s::JOSH_OPEN,
            |this, vals, w, cx| {
                let folders = folder_list(vals.first().map(String::as_str).unwrap_or(""));
                this.open_folder_view(folders, w, cx);
            },
        );
    }

    /// "Split folder into a new repo…": asks for the folder and the new repository's place, then
    /// opens the new repository in a tab.
    pub(super) fn prompt_split(
        &mut self,
        folder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let leaf = folder.rsplit('/').next().unwrap_or(&folder).to_string();
        let dest = state
            .repo
            .root
            .parent()
            .unwrap_or(Path::new(""))
            .join(format!("{}-{leaf}", state.repo.name()));
        self.prompt(
            window,
            cx,
            s::JOSH_SPLIT_TITLE,
            vec![
                (s::JOSH_SPLIT_FOLDER_FIELD, folder),
                (s::JOSH_SPLIT_DEST, dest.display().to_string()),
            ],
            s::JOSH_SPLIT_OK,
            |this, vals, w, cx| {
                let (program, root, branch) = match this.josh_ready() {
                    Ok(r) => r,
                    Err(e) => {
                        this.op_error = Some(e);
                        cx.notify();
                        return;
                    }
                };
                let folders = folder_list(vals.first().map(String::as_str).unwrap_or(""));
                let dest = PathBuf::from(vals.get(1).cloned().unwrap_or_default());
                if dest.as_os_str().is_empty() {
                    return;
                }
                let source = this
                    .repo
                    .as_ref()
                    .map(|s| s.repo.root.clone())
                    .unwrap_or_default();
                if let Err(e) = View::new(&root, &source, &branch, &folders) {
                    this.op_error = Some(filter_message(&e));
                    cx.notify();
                    return;
                }
                this.op_notice = Some(s::JOSH_OPENING.to_string());
                let d2 = dest.clone();
                this.run_write_with(
                    w,
                    cx,
                    move |r| {
                        let josh = Josh::new(program, r.git.log.clone());
                        josh.split(r, &root, &branch, &folders, &d2)
                            .map(|_| ())
                            .map_err(|e| error_text(&e))
                    },
                    move |this, (), w, cx| {
                        this.op_notice = Some(format!("{} {}", s::JOSH_SPLIT_DONE, dest.display()));
                        this.open_repo_in(dest.clone(), Target::NewTab, w, cx);
                        this.refresh_soon(cx);
                    },
                );
            },
        );
    }

    /// "Clear josh data", confirmed.
    pub(super) fn confirm_clear_josh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm(
            window,
            cx,
            s::JOSH_CLEAR_TITLE,
            s::JOSH_CLEAR_BODY.into(),
            s::JOSH_CLEAR,
            |this, w, cx| {
                this.run_write_with(
                    w,
                    cx,
                    |r| josh::clear(r, josh::views_root().as_deref()).map_err(|e| error_text(&e)),
                    |this, n: usize, _, cx| {
                        this.op_notice = Some(format!("{} {n}", s::JOSH_CLEARED));
                        this.refresh_soon(cx);
                    },
                )
            },
        );
    }

    /// Update (`write = false`) or write back (`write = true`) the view this tab shows.
    pub(super) fn sync_view(&mut self, write: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let (Some(view), Some(program)) = (state.josh.view.clone(), state.josh.program.clone())
        else {
            self.op_error = Some(s::JOSH_NEEDED.to_string());
            cx.notify();
            return;
        };
        self.run_write_with(
            window,
            cx,
            move |r| {
                let source = Repo::open(&r.git.program, &view.source, &r.git.log)
                    .map_err(|e| error_text(&e))?;
                let mut source = source;
                source.git.env = r.git.env.clone();
                let josh = Josh::new(program, r.git.log.clone());
                if write {
                    josh.write_back(&source, &view)
                        .map(|w| match w {
                            WriteBack::Nothing => s::JOSH_NOTHING.to_string(),
                            WriteBack::Written { commits } => {
                                format!("{} {commits}", s::JOSH_WRITTEN)
                            }
                        })
                        .map_err(|e| error_text(&e))
                } else {
                    josh.update(&source, &view)
                        .map(|sync| sync_notice(sync, &view.branch).unwrap_or_default())
                        .map_err(|e| error_text(&e))
                }
            },
            move |this, notice: String, _, cx| {
                this.op_notice = Some(notice);
                this.refresh_soon(cx);
                if let Some(src) = this
                    .repo
                    .as_ref()
                    .and_then(|s| s.josh.view.as_ref())
                    .map(|v| v.source.clone())
                {
                    cx.defer(move |cx| app_state::repo_changed(src, None, cx));
                }
            },
        );
    }

    /// The folder menu of a file tree: folder views when josh is found, greyed out with
    /// "Install josh" when not. Nothing inside a view's own tab (no view of a view).
    pub(super) fn folder_menu(
        &self,
        folder: String,
        cx: &mut Context<Self>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let weak = cx.entity().downgrade();
        let state = self.repo.as_ref();
        let in_view = state.is_some_and(|s| s.josh.view.is_some());
        let found = state.is_some_and(|s| s.josh.program.is_some()) && !self.busy;
        move |menu, _, _| {
            if in_view {
                return menu;
            }
            let item = |label: &'static str, f: super::staging::Then| {
                let weak = weak.clone();
                PopupMenuItem::new(label)
                    .disabled(!found)
                    .on_click(move |_, w, cx| {
                        let f = f.clone();
                        let _ = weak.update(cx, |this, cx| f(this, w, cx));
                    })
            };
            let (a, b, c) = (folder.clone(), folder.clone(), folder.clone());
            let mut menu = menu
                .item(item(
                    s::JOSH_OPEN_FOLDER,
                    std::rc::Rc::new(move |t, w, cx| t.open_folder_view(vec![a.clone()], w, cx)),
                ))
                .item(item(
                    s::JOSH_FOLDER_HISTORY,
                    std::rc::Rc::new(move |t, w, cx| t.open_folder_view(vec![b.clone()], w, cx)),
                ))
                .item(item(
                    s::JOSH_SPLIT_FOLDER,
                    std::rc::Rc::new(move |t, w, cx| t.prompt_split(c.clone(), w, cx)),
                ));
            if !found {
                let weak = weak.clone();
                menu = menu
                    .separator()
                    .item(
                        PopupMenuItem::new(s::JOSH_INSTALL).on_click(move |_, w, cx| {
                            let _ = weak.update(cx, |this, cx| this.install_josh(w, cx));
                        }),
                    );
            }
            menu
        }
    }

    /// The banner of a tab showing a folder view: whose view it is, Update and Write back.
    pub(super) fn render_view_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme();
        let state = self.repo.as_ref()?;
        let view = state.josh.view.as_ref()?;
        let ready = state.josh.program.is_some() && !self.busy;
        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_1()
                .bg(theme.info.opacity(0.15))
                .child(
                    clip(
                        "josh-view",
                        format!(
                            "{} {} ({}), {}",
                            s::JOSH_VIEW_OF,
                            view.source.display(),
                            view.label(),
                            view.branch
                        ),
                    )
                    .flex_1(),
                )
                .child(crate::ui::toolbar::pointer(
                    Button::new("josh-update")
                        .small()
                        .label(s::JOSH_UPDATE)
                        .disabled(!ready)
                        .on_click(cx.listener(|this, _, w, cx| this.sync_view(false, w, cx)))
                        .map(crate::ui::size::small),
                    !(!ready),
                ))
                .child(crate::ui::toolbar::pointer(
                    Button::new("josh-write")
                        .small()
                        .primary()
                        .label(format!("{} → {}", s::JOSH_WRITE_BACK, view.branch))
                        .disabled(!ready)
                        .on_click(cx.listener(|this, _, w, cx| this.sync_view(true, w, cx)))
                        .map(crate::ui::size::small),
                    !(!ready),
                ))
                .into_any_element(),
        )
    }

    /// The FOLDER VIEWS section of the repository settings page.
    pub(super) fn render_josh_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let found = state.josh.program.is_some();
        let mut col = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .pt_3()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(s::JOSH_SECTION),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().w(px(220.)).flex_none().child(s::JOSH_PROGRAM))
                    .child(
                        clip(
                            "rs-josh",
                            state.josh.program.as_ref().map_or(
                                s::JOSH_NOT_FOUND.to_string(),
                                |p| match self.repo_page_josh_version() {
                                    Some(v) => format!("{} ({v})", p.display()),
                                    None => p.display().to_string(),
                                },
                            ),
                        )
                        .flex_1(),
                    ),
            );
        let mut buttons = div().flex().flex_wrap().gap_2().pt_1();
        if !found {
            buttons = buttons.child(crate::ui::toolbar::pointer(
                Button::new("rs-josh-install")
                    .small()
                    .primary()
                    .label(s::JOSH_INSTALL)
                    .on_click(cx.listener(|this, _, w, cx| this.install_josh(w, cx)))
                    .map(crate::ui::size::small),
                true,
            ));
        }
        let in_view = state.josh.view.is_some();
        buttons = buttons
            .child(crate::ui::toolbar::pointer(
                Button::new("rs-josh-combined")
                    .small()
                    .label(s::JOSH_COMBINED)
                    .disabled(!found || self.busy || in_view)
                    .on_click(cx.listener(|this, _, w, cx| this.prompt_combined_view(w, cx)))
                    .map(crate::ui::size::small),
                !(!found || self.busy || in_view),
            ))
            .child(crate::ui::toolbar::pointer(
                Button::new("rs-josh-split")
                    .small()
                    .label(s::JOSH_SPLIT_FOLDER)
                    .disabled(!found || self.busy || in_view)
                    .on_click(cx.listener(|this, _, w, cx| this.prompt_split(String::new(), w, cx)))
                    .map(crate::ui::size::small),
                !(!found || self.busy || in_view),
            ))
            .child(crate::ui::toolbar::pointer(
                Button::new("rs-josh-clear")
                    .small()
                    .danger()
                    .label(s::JOSH_CLEAR)
                    .disabled(self.busy || in_view)
                    .on_click(cx.listener(|this, _, w, cx| this.confirm_clear_josh(w, cx)))
                    .map(crate::ui::size::small),
                !(self.busy || in_view),
            ));
        col = col.child(buttons);
        if state.josh.views.is_empty() {
            col = col.child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::JOSH_VIEWS_NONE),
            );
        }
        for (i, v) in state.josh.views.iter().enumerate() {
            let work = v.work();
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        clip(
                            ("rs-josh-view", i),
                            format!("{}  ({})", v.label(), v.branch),
                        )
                        .flex_1(),
                    )
                    .child(crate::ui::toolbar::pointer(
                        Button::new(("rs-josh-open", i))
                            .small()
                            .label(s::JOSH_OPEN)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.open_repo_in(work.clone(), Target::NewTab, w, cx)
                            }))
                            .map(crate::ui::size::small),
                        true,
                    )),
            );
        }
        col.into_any_element()
    }
}

/// The plain-words outcome of an update, if worth saying.
fn sync_notice(sync: Sync, branch: &str) -> Option<String> {
    match sync {
        Sync::Updated => Some(s::JOSH_UPDATED.to_string()),
        Sync::Current { .. } => Some(s::JOSH_CURRENT.to_string()),
        Sync::Diverged { .. } => Some(format!("{}{branch}", s::JOSH_DIVERGED)),
    }
}

#[cfg(test)]
mod tests {
    use super::folder_list;

    #[test]
    fn folder_lists() {
        assert_eq!(
            folder_list(" frontend, backend/api ,,"),
            ["frontend", "backend/api"]
        );
        assert!(folder_list("  ").is_empty());
    }
}
