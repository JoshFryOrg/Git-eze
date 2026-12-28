//! A working-tree file's row action, right-click menu and its file actions.

use super::*;

impl Tab {
    /// Stashes this one file's changes, leaving the rest.
    pub(in crate::ui::tab) fn stash_file(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.doing(s::SETTING_ASIDE, "");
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
    pub(in crate::ui::tab) fn open_difftool(
        &mut self,
        path: String,
        staged: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.doing(s::OPENING_TOOL, "");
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
    pub(in crate::ui::tab) fn save_file_patch(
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
                    this.doing(s::SAVING_PATCH, "");
                    this.run_write(
                        window,
                        cx,
                        move |r| async move {
                            r.create_file_patch(&path, staged, &file)
                                .await
                                .map_err(|e| super::branches::error_text(&e))
                        },
                        move |this, _, _| {
                            this.op_notice = Some(crate::msg!("patch-saved-shown", shown))
                        },
                    );
                });
            }
        })
        .detach();
    }

    /// Deletes the file from the folder, after asking.
    pub(in crate::ui::tab) fn delete_file(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.repo.as_ref().map(|s| s.repo.root.clone()) else {
            return;
        };
        let desc = format!("{path}\n\n{}", s::DELETE_FILE_BODY);
        self.confirm(
            window,
            cx,
            s::DELETE_FILE_TITLE.get(),
            desc,
            s::DELETE_FILE.get(),
            move |this, window, cx| {
                let (root, path) = (root.clone(), path.clone());
                this.doing(s::DELETING_FILE, "");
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

    /// The Stage / Unstage button shown on a hovered row.
    pub(in crate::ui::tab) fn row_action(
        &self,
        kind: ListKind,
        path: String,
        key: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if kind == ListKind::Conflicted {
            return Some(
                crate::ui::button::in_row(crate::ui::button::primary(
                    ("row-action", key),
                    crate::ui::button::Size::Small,
                ))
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
            crate::ui::button::in_row(crate::ui::button::secondary(
                ("row-action", key),
                crate::ui::button::Size::Small,
            ))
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
    pub(in crate::ui::tab) fn file_menu(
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
            // With several commits picked, the list is the run's: the newest picked commit.
            ListKind::Commit if self.marked.len() > 1 && self.picked.is_some() => {
                let p = self.picked.as_ref().expect("checked");
                let gone = matches!(&p.files, Some(Ok(a))
                    if a.files.iter().any(|f| f.path == path && f.status == 'D'));
                (Some(p.newest.clone()), gone)
            }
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
                            s::RESOLVE.get(),
                            Rc::new(move |this, w, cx| this.open_conflict(a.clone(), w, cx)),
                        ))
                        .item(item(
                            s::TAKE_OURS_FILE.get(),
                            Rc::new(move |this, w, cx| {
                                this.resolve_path(b.clone(), w, cx, move |r, p| async move {
                                    let (r, p) = (&r, &p);
                                    r.take_side(p, crate::git::conflict::Side::Ours).await
                                })
                            }),
                        ))
                        .item(item(
                            s::TAKE_THEIRS_FILE.get(),
                            Rc::new(move |this, w, cx| {
                                this.resolve_path(c.clone(), w, cx, move |r, p| async move {
                                    let (r, p) = (&r, &p);
                                    r.take_side(p, crate::git::conflict::Side::Theirs).await
                                })
                            }),
                        ));
                    if has_tool {
                        menu = menu.item(item(
                            s::OPEN_MERGE_TOOL.get(),
                            Rc::new(move |this, w, cx| this.run_merge_tool(d.clone(), w, cx)),
                        ));
                    }
                    menu = menu.item(item(
                        s::MARK_RESOLVED.get(),
                        Rc::new(move |this, w, cx| this.stage_paths(vec![p.clone()], w, cx)),
                    ));
                } else if kind == ListKind::Staged {
                    menu = menu.item(item(
                        s::UNSTAGE.get(),
                        Rc::new(move |this, w, cx| this.unstage_paths(vec![p.clone()], w, cx)),
                    ));
                } else {
                    menu = menu.item(item(
                        s::STAGE.get(),
                        Rc::new(move |this, w, cx| this.stage_paths(vec![p.clone()], w, cx)),
                    ));
                }
                if kind != ListKind::Conflicted {
                    let e = entry.clone();
                    let staged = kind == ListKind::Staged;
                    menu = menu.item(item(
                        s::DISCARD.get(),
                        Rc::new(move |this, w, cx| this.discard_file(e.clone(), staged, w, cx)),
                    ));
                }
                if kind != ListKind::Conflicted {
                    let staged = kind == ListKind::Staged;
                    let ep = entry.path.clone();
                    let (a, b, c, d) = (ep.clone(), ep.clone(), ep.clone(), ep);
                    menu = menu
                        .item(item(
                            s::STASH_FILE.get(),
                            Rc::new(move |this, w, cx| this.stash_file(a.clone(), w, cx)),
                        ))
                        .item(item(
                            s::OPEN_DIFF_TOOL.get(),
                            Rc::new(move |this, w, cx| {
                                this.open_difftool(b.clone(), staged, w, cx)
                            }),
                        ))
                        .item(item(
                            s::CREATE_FILE_PATCH.get(),
                            Rc::new(move |this, w, cx| {
                                this.save_file_patch(c.clone(), staged, w, cx)
                            }),
                        ))
                        .item(item(
                            s::DELETE_FILE.get(),
                            Rc::new(move |this, w, cx| this.delete_file(d.clone(), w, cx)),
                        ));
                }
                if kind == ListKind::Unstaged {
                    let (weak, ipath) = (weak.clone(), entry.path.clone());
                    menu = crate::ui::menus::sub(
                        menu.separator(),
                        s::IGNORE_SUBMENU.get(),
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
            crate::ui::menus::sub(menu, s::OPEN_SUBMENU.get(), window, cx, move |m, _, _| {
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
}
