//! Git LFS in the tab: its banner, file menu items, marks and the diff's extras.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    /// The banner when the repository uses LFS and git-lfs is missing or not set up.
    pub(in crate::ui::tab) fn render_lfs_banner(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let state = self.repo.as_ref()?;
        if state.repo.bare {
            return Some(
                crate::ui::pattern::banner(crate::ui::pattern::Tone::Info, cx)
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
            crate::ui::pattern::banner(crate::ui::pattern::Tone::Warning, cx)
                .child(div().flex_1().min_w_0().child(if missing {
                    s::LFS_MISSING
                } else {
                    s::LFS_NOT_SET_UP
                }))
                .when(!missing, |d| {
                    d.child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary("lfs-install", crate::ui::button::Size::Small)
                            .label(s::LFS_SET_UP)
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.doing(s::UPDATING_LFS, "");
                                this.run_write(
                                    w,
                                    cx,
                                    move |r| async move {
                                        let r = &r;
                                        r.lfs_install().await.map_err(|e| error_text(&e))
                                    },
                                    |_, _, _| {},
                                );
                            })),
                        !(self.busy),
                    ))
                })
                .into_any_element(),
        )
    }

    /// The LFS items of a working-tree file's menu (track the file or its type, stop tracking,
    /// lock / unlock), as a builder the menu calls each time it opens.
    pub(in crate::ui::tab) fn lfs_file_items(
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
                plan.push(LfsItem::Track(s::LFS_TRACK_FILE.get(), file_pat));
                if let Some(e) = ext_pat {
                    plan.push(LfsItem::Track(s::LFS_TRACK_EXT.get(), e));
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
                    LfsItem::Untrack(_) => s::LFS_UNTRACK.get(),
                    LfsItem::Lock(_) => s::LFS_LOCK.get(),
                    LfsItem::Unlock(_) => s::LFS_UNLOCK.get(),
                    LfsItem::Break(..) => s::LFS_FORCE_UNLOCK.get(),
                };
                menu = menu.item(
                    crate::ui::menus::item(label).on_click(move |_, window, cx| {
                        let it = it.clone();
                        let _ = weak.update(cx, |this, cx| this.run_lfs_item(it, window, cx));
                    }),
                );
            }
            menu.separator()
        }
    }

    pub(in crate::ui::tab) fn run_lfs_item(
        &mut self,
        it: LfsItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reread =
            |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| this.read_lfs_locks(cx);
        match it {
            LfsItem::Break(p, owner) => self.confirm(
                window,
                cx,
                s::LFS_FORCE_UNLOCK_TITLE.get(),
                crate::msg!("lfs-force-unlock-body-path", path = p, owner),
                s::LFS_FORCE_UNLOCK.get(),
                move |this, window, cx| {
                    let p = p.clone();
                    this.doing(s::UPDATING_LFS, "");
                    this.run_write(
                        window,
                        cx,
                        move |r| async move {
                            let r = &r;
                            r.lfs_unlock(&p, true).await.map_err(|e| error_text(&e))
                        },
                        reread,
                    );
                },
            ),
            other => {
                self.doing(s::UPDATING_LFS, "");
                self.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            match &other {
                                LfsItem::Track(_, p) => r.lfs_track(p).await,
                                LfsItem::Untrack(p) => r.lfs_untrack(p).await,
                                LfsItem::Lock(p) => r.lfs_lock(p).await,
                                LfsItem::Unlock(p) => r.lfs_unlock(p, false).await,
                                LfsItem::Break(..) => Ok(()),
                            }
                            .map_err(|e| error_text(&e))
                        }
                    },
                    reread,
                )
            }
        }
    }

    /// Reads locks from the LFS server (network, through git-lfs): on request only.
    pub(in crate::ui::tab) fn read_lfs_locks(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if !state.lfs.used || state.lfs.version.is_none() {
            return;
        }
        let repo = state.repo.clone();
        let root = repo.root.clone();
        cx.spawn(async move |this, cx| {
            let locks = async move { repo.lfs_locks().await }.await;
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
    pub(in crate::ui::tab) fn lfs_marks(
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
                    .radius_row()
                    .text_xs()
                    .border_1()
                    .border_color(theme.muted_foreground)
                    .text_color(theme.muted_foreground)
                    .child(s::LFS_BADGE)
                    .tooltip(crate::ui::menus::tip(s::LFS_BADGE_TIP))
                    .into_any_element(),
            );
        }
        if let Some(Ok(locks)) = &state.lfs.locks
            && let Some(l) = locks.get(path)
        {
            let tip = if l.ours {
                s::LFS_LOCKED_BY_YOU.to_string()
            } else {
                crate::msg!("lfs-locked-by-owner", owner = l.owner)
            };
            out.push(
                div()
                    .id(SharedString::from(format!("lock-{key}-{path}")))
                    .flex_none()
                    .child(
                        crate::ui::icons::inline(crate::ui::icons::LOCKED).text_color(if l.ours {
                            theme.muted_foreground
                        } else {
                            theme.warning
                        }),
                    )
                    .tooltip(crate::ui::menus::tip(tip.clone()))
                    .into_any_element(),
            );
        }
        out
    }

    /// After a patch loads: a submodule change gets its commit summary, an LFS pointer change
    /// its sizes and (for an image) the real content.
    pub(in crate::ui::tab) fn load_diff_extra(
        &mut self,
        source: &PatchSource,
        text: &str,
        binary: bool,
        cx: &mut Context<Self>,
    ) {
        self.diff_extra = None;
        self.load_rendered(cx);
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
                let summary = async move {
                    repo.submodule_summary(&path, old.as_deref(), new.as_deref())
                        .await
                }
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
            if super::file_preview::wants_preview(&path, binary) {
                self.load_file_view(
                    super::file_preview::Target::Diff(source.clone()),
                    false,
                    binary,
                    cx,
                );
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
            // git is awaited; the file read and cache write go off the UI thread.
            let preview = match lfs_bytes(&repo, &src, &path).await {
                Ok(bytes) => {
                    cx.background_spawn(async move { lfs_store(bytes, &path, &oid) })
                        .await
                }
                Err(e) => Err(e),
            };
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

    /// The submodule summary or LFS view; `true` in the second value hides the pointer text.
    pub(in crate::ui::tab) fn render_diff_extra(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, bool)> {
        let theme = cx.theme().clone();
        let short = |id: &str| id[..id.len().min(8)].to_string();
        match self.diff_extra.as_ref()? {
            DiffExtra::Submodule { path, summary } => {
                // Only a long list of commits scrolls: the scrollbar wrapper always fills its
                // maximum height, which left a tall empty band under a one-line summary.
                let long = matches!(summary, Some(Summary::Commits(c)) if c.len() > SUB_LIST_ROWS);
                let heading = match summary {
                    Some(Summary::Added(_) | Summary::Removed(_)) => s::SUB_HEADING,
                    _ => s::SUB_CHANGE,
                };
                let mut col = div()
                    .id("sub-summary")
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{heading} {path}")),
                    );
                match summary {
                    None => {}
                    Some(Summary::Added(id)) => {
                        col = col.child(crate::msg!("sub-added-commit", commit = short(id)))
                    }
                    Some(Summary::Removed(id)) => {
                        col = col.child(crate::msg!("sub-removed-commit", commit = short(id)))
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
                                crate::msg!(
                                    "sub-backwards-commit",
                                    commit = short(&sc.id),
                                    subject = sc.subject
                                )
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
                let col = if long {
                    col.max_h(px(220.))
                        .overflow_y_scrollbar()
                        .into_any_element()
                } else {
                    col.into_any_element()
                };
                Some((col, false))
            }
            DiffExtra::File(view) => Some((self.render_file_view(view, cx), view.binary)),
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
                                    .radius_row()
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
                    .child(crate::msg!(
                        "lfs-sizes",
                        before = size(old),
                        after = size(new)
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
                                .child(crate::msg!("lfs-not-downloaded-e", e)),
                        )
                    }
                    None => {}
                }
                Some((col.into_any_element(), true))
            }
        }
    }
}
