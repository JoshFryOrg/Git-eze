//! Folder views with josh (phase 12b): the folder menu in file trees ("Open folder as its own
//! repo", "Folder history", "Split folder into a new repo…"), the FOLDER VIEWS section of the
//! repository settings page (combined views, the list of views, "Clear josh data"), and the
//! banner of a tab that shows a view (Update, Write back). The work is in `crate::josh`; every
//! call runs off the UI thread through `run_write_with`. With no josh program the items are
//! greyed out with "Install josh" (the phase 13c installer, `josh::request_install`).

use std::path::{Path, PathBuf};

use gpui_kit::component::Disableable as _;

use super::branches::error_text;
use super::tools::Target;
use super::*;
use crate::josh::{self, FilterError, Josh, Sync, View, WriteBack};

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
        FilterError::Empty => crate::msg!("josh-bad-folder-both"),
        FilterError::Outside(f) => crate::msg!("josh-bad-folder-f", f),
        FilterError::Unsupported(f) => crate::msg!("josh-unsupported-f", f),
    }
}

impl Tab {
    /// The josh program, the views folder and the branch a new view follows, or why not.
    fn josh_ready(&self) -> Result<(PathBuf, PathBuf, String), String> {
        let state = self.repo.as_ref().ok_or_else(String::new)?;
        if !state.repo.format.is_sha1() {
            return Err(s::JOSH_SHA1_ONLY.to_string());
        }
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
        self.doing(s::OPENING_VIEW, "");
        self.run_write_with(
            window,
            cx,
            move |r| async move {
                let r = &r;
                {
                    let josh = Josh::new(program, r.git.log.clone());
                    josh.open_view(r, &root, &branch, &folders)
                        .await
                        .map_err(|e| error_text(&e))
                }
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
            s::JOSH_COMBINED_TITLE.get(),
            vec![(s::JOSH_FOLDERS.get(), String::new())],
            s::JOSH_OPEN.get(),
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
            s::JOSH_SPLIT_TITLE.get(),
            vec![
                (s::JOSH_SPLIT_FOLDER_FIELD.get(), folder),
                (s::JOSH_SPLIT_DEST.get(), dest.display().to_string()),
            ],
            s::JOSH_SPLIT_OK.get(),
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
                let d2 = dest.clone();
                this.doing(s::SPLITTING, "");
                this.run_write_with(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            let josh = Josh::new(program, r.git.log.clone());
                            josh.split(r, &root, &branch, &folders, &d2)
                                .await
                                .map(|_| ())
                                .map_err(|e| error_text(&e))
                        }
                    },
                    move |this, (), w, cx| {
                        this.op_notice =
                            Some(crate::msg!("josh-split-done-path", path = dest.display()));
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
            s::JOSH_CLEAR_TITLE.get(),
            s::JOSH_CLEAR_BODY.into(),
            s::JOSH_CLEAR.get(),
            |this, w, cx| {
                this.doing(s::CLEARING_VIEWS, "");
                this.run_write_with(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        josh::clear(r, josh::views_root().as_deref())
                            .await
                            .map_err(|e| error_text(&e))
                    },
                    |this, _: usize, _, cx| {
                        this.op_notice = Some(s::JOSH_CLEARED.to_string());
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
        self.doing(s::WRITING_BACK, "");
        self.run_write_with(
            window,
            cx,
            move |r| async move {
                let r = &r;
                {
                    let source = Repo::open(&r.git.program, &view.source, &r.git.log)
                        .await
                        .map_err(|e| error_text(&e))?;
                    let mut source = source;
                    source.git.env = r.git.env.clone();
                    let josh = Josh::new(program, r.git.log.clone());
                    if write {
                        josh.write_back(&source, &view)
                            .await
                            .map(|w| match w {
                                WriteBack::Nothing => s::JOSH_NOTHING.to_string(),
                                WriteBack::Written { commits } => {
                                    crate::msg!("josh-written-commits", commits)
                                }
                            })
                            .map_err(|e| error_text(&e))
                    } else {
                        josh.update(&source, &view)
                            .await
                            .map(|sync| sync_notice(sync, &view.branch).unwrap_or_default())
                            .map_err(|e| error_text(&e))
                    }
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

    /// The folder menu of a file tree: Stage or Unstage in a working-tree list, then "Open folder as its own repo" and "Split folder" once josh
    /// is installed (S4c: hidden until then; Settings' Repository group installs it). Nothing
    /// inside a view's own tab (no view of a view).
    pub(super) fn folder_menu(
        &self,
        at: super::staging::folder::FolderOf,
        cx: &mut Context<Self>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let weak = cx.entity().downgrade();
        let state = self.repo.as_ref();
        let in_view = state.is_some_and(|s| s.josh.view.is_some());
        // josh reads objects as SHA-1 only (`rulebook/git-integration.md`, phase 13g).
        let sha1 = state.is_none_or(|s| s.repo.format.is_sha1());
        let found = sha1 && state.is_some_and(|s| s.josh.program.is_some());
        let busy = self.busy;
        let staging = at.menu_item();
        let folder = at.path;
        move |mut menu, _, _| {
            let item = |label: &'static str, f: super::staging::Then| {
                let weak = weak.clone();
                crate::ui::menus::item(label)
                    .disabled(busy)
                    .on_click(move |_, w, cx| {
                        let f = f.clone();
                        let _ = weak.update(cx, |this, cx| f(this, w, cx));
                    })
            };
            if let Some((label, then)) = staging.clone() {
                menu = menu.item(item(label, then));
            }
            if in_view || !found {
                return menu;
            }
            let (a, c) = (folder.clone(), folder.clone());
            menu.item(item(
                s::JOSH_OPEN_FOLDER.get(),
                std::rc::Rc::new(move |t, w, cx| t.open_folder_view(vec![a.clone()], w, cx)),
            ))
            .item(item(
                s::JOSH_SPLIT_FOLDER.get(),
                std::rc::Rc::new(move |t, w, cx| t.prompt_split(c.clone(), w, cx)),
            ))
        }
    }

    /// The banner of a tab showing a folder view: whose view it is, Update and Write back.
    pub(super) fn render_view_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.repo.as_ref()?;
        let view = state.josh.view.as_ref()?;
        let ready = state.josh.program.is_some() && state.repo.format.is_sha1() && !self.busy;
        Some(
            crate::ui::pattern::banner(crate::ui::pattern::Tone::Info, cx)
                .child(
                    // The repository's name and the folders; its full path is in the tooltip.
                    div()
                        .id("josh-view-box")
                        .flex_1()
                        .min_w_0()
                        .tooltip(crate::ui::menus::tip(view.source.display().to_string()))
                        .child(clip(
                            "josh-view",
                            crate::msg!(
                                "josh-view-of-name-label",
                                name = view
                                    .source
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default(),
                                label = view.label()
                            ),
                        )),
                )
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("josh-update", crate::ui::button::Size::Small)
                        .label(s::JOSH_UPDATE)
                        .disabled(!ready)
                        .on_click(cx.listener(|this, _, w, cx| this.sync_view(false, w, cx))),
                    !(!ready),
                ))
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::primary("josh-write", crate::ui::button::Size::Small)
                        .label(crate::msg!("josh-write-back-branch", branch = view.branch))
                        .disabled(!ready)
                        .on_click(cx.listener(|this, _, w, cx| this.sync_view(true, w, cx))),
                    !(!ready),
                ))
                .into_any_element(),
        )
    }

    /// Settings' folder views, under the repository's "More options" once josh is installed.
    pub(super) fn render_josh_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let found = state.josh.program.is_some();
        let mut col = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(crate::ui::pattern::heading(s::JOSH_SECTION));
        let mut buttons = div().flex().flex_wrap().gap_2().pt_1();
        let in_view = state.josh.view.is_some();
        buttons = buttons
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::secondary("rs-josh-combined", crate::ui::button::Size::Small)
                    .label(s::JOSH_COMBINED)
                    .disabled(!found || self.busy || in_view)
                    .on_click(cx.listener(|this, _, w, cx| this.prompt_combined_view(w, cx))),
                !(!found || self.busy || in_view),
            ))
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::secondary("rs-josh-split", crate::ui::button::Size::Small)
                    .label(s::JOSH_SPLIT_FOLDER)
                    .disabled(!found || self.busy || in_view)
                    .on_click(
                        cx.listener(|this, _, w, cx| this.prompt_split(String::new(), w, cx)),
                    ),
                !(!found || self.busy || in_view),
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
                        crate::ui::button::secondary(
                            ("rs-josh-open", i),
                            crate::ui::button::Size::Small,
                        )
                        .label(s::JOSH_OPEN)
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.open_repo_in(work.clone(), Target::NewTab, w, cx)
                        })),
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
        Sync::Diverged { .. } => Some(crate::msg!("josh-diverged-on", branch)),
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
