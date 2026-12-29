//! Staging and unstaging a whole folder of the file lists' tree view.

use super::*;

/// A folder row of a working-tree list: its path and the changed files under it.
#[derive(Clone)]
pub(in crate::ui::tab) struct FolderOf {
    pub kind: ListKind,
    pub path: String,
    pub files: Vec<String>,
}

impl FolderOf {
    /// What the row's button and menu do: Stage, Unstage, or nothing (a commit's list, or files
    /// in conflict, which are resolved one by one).
    fn stages(&self) -> Option<bool> {
        match self.kind {
            ListKind::Unstaged => Some(true),
            ListKind::Staged => Some(false),
            ListKind::Commit | ListKind::Conflicted => None,
        }
    }

    /// The menu item's words and action, when there is one.
    pub fn menu_item(&self) -> Option<(&'static str, Then)> {
        let stage = self.stages()?;
        let folder = self.clone();
        let then: Then = Rc::new(move |t, w, cx| t.stage_folder(folder.clone(), stage, w, cx));
        Some((folder_words(stage), then))
    }
}

fn folder_words(stage: bool) -> &'static str {
    if stage {
        s::STAGE_FOLDER.get()
    } else {
        s::UNSTAGE_FOLDER.get()
    }
}

impl Tab {
    /// Stages (or unstages) every change under the folder in one git command. Files in conflict
    /// there are left: staging one would say it is resolved.
    fn stage_folder(
        &mut self,
        folder: FolderOf,
        stage: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let FolderOf { path, files, .. } = folder;
        if !stage {
            self.doing(s::UNSTAGING, &path);
            self.run_write(
                window,
                cx,
                move |r| async move { r.unstage_folder(&path).await.map_err(|e| e.to_string()) },
                |_, _, _| {},
            );
            return;
        }
        self.with_marker_check(files, window, cx, move |this, window, cx| {
            let path = path.clone();
            this.doing(s::STAGING, &path);
            this.run_write(
                window,
                cx,
                move |r| async move { r.stage_folder(&path).await.map_err(|e| e.to_string()) },
                |_, _, _| {},
            );
        });
    }

    /// The Stage / Unstage button of a folder row. Always drawn, so Tab reaches it.
    pub(in crate::ui::tab) fn folder_action(
        &self,
        id: &'static str,
        key: usize,
        folder: &FolderOf,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let stage = folder.stages()?;
        let icon = if stage {
            crate::ui::icons::STAGE
        } else {
            crate::ui::icons::UNSTAGE
        };
        let id = SharedString::from(format!("{id}-folder-action-{key}"));
        let words = folder_words(stage);
        let folder = folder.clone();
        Some(
            crate::ui::button::in_row(crate::ui::button::icon(id, icon, words, false))
                .disabled(self.busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.stage_folder(folder.clone(), stage, window, cx);
                }))
                .into_any_element(),
        )
    }
}
