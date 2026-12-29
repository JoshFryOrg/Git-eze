//! The diff in the centre: its header, tools and the changed-file rows.

use super::*;
use crate::ui::zoom::px;

/// A file's name, then its folder, small and muted: short of room, the folder gives way first.
fn file_label(
    id: &str,
    key: usize,
    path: String,
    theme: &gpui_kit::component::Theme,
) -> Vec<AnyElement> {
    let name_id = SharedString::from(format!("{id}-label-{key}"));
    match path.trim_end_matches('/').rfind('/') {
        None => vec![clip(name_id, path).flex_1().into_any_element()],
        Some(at) => vec![
            clip(name_id, path[at + 1..].to_string())
                .flex_shrink(1.)
                .into_any_element(),
            clip(
                SharedString::from(format!("{id}-folder-{key}")),
                path[..at].to_string(),
            )
            .flex_grow(1.)
            .flex_shrink(1000.)
            .text_xs()
            .text_color(theme.muted_foreground)
            .into_any_element(),
        ],
    }
}

impl Tab {
    pub(in crate::ui::tab) fn render_diff(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let source = self.diff_open.clone().expect("diff open");
        let split = self.diff_split;
        let ws = self.diff_ws();
        // Submodule summary above the diff; LFS view in place of the pointer text.
        let (extra, hide_text) = match self.render_diff_extra(cx) {
            Some((e, hide)) => (Some(e), hide),
            None => (None, false),
        };
        let label = match &source {
            PatchSource::Commit { file, .. }
            | PatchSource::Range { file, .. }
            | PatchSource::Between { file, .. } => file.path.clone(),
            PatchSource::Compare { file, .. } => crate::msg!("vs-worktree-path", path = file.path),
            PatchSource::Staged { path } => crate::msg!("staged-path", path),
            PatchSource::Unstaged { path } | PatchSource::Untracked { path } => {
                crate::msg!("unstaged-path", path)
            }
            PatchSource::Blob { rev, path } => format!("{path} ({})", &rev[..rev.len().min(8)]),
        };
        let words = self.diff_words;
        let whole = self.whole_file;
        let find_bar = self.render_diff_find(cx);
        div()
            .id("diff-pane")
            .key_context("Diff")
            .track_focus(&self.diff_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| window_focus(w, &this.diff_focus, cx)),
            )
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .map(crate::ui::size::pane_header)
                    .overflow_hidden()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(clip("diff-path", label).flex_1().min_w(px(48.)))
                    // On a narrow pane the buttons scroll sideways (shaded at a hidden edge) and
                    // Close stays in reach; they used to run past the pane's edge, Close with them.
                    .child(
                        div()
                            .relative()
                            .flex_shrink(1.)
                            .min_w_0()
                            .child(
                                div()
                                    .id("diff-head-tools")
                                    .overflow_x_scroll()
                                    .track_scroll(&self.diff_head_h)
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child({
                                        let weak = cx.entity().downgrade();
                                        crate::ui::button::icon_segmented(
                                            "diff-mode",
                                            vec![
                                                IconSegment {
                                                    icon: icons::DIFF_UNIFIED,
                                                    tip: s::DIFF_UNIFIED_TIP.into(),
                                                    chosen: !split,
                                                },
                                                IconSegment {
                                                    icon: icons::DIFF_SPLIT,
                                                    tip: s::DIFF_SPLIT_TIP.into(),
                                                    chosen: split,
                                                },
                                            ],
                                            move |i, _, cx| {
                                                let _ = weak.update(cx, |this, cx| {
                                                    this.set_diff_split(i == 1, cx)
                                                });
                                            },
                                            theme.border,
                                        )
                                    })
                                    .child({
                                        let weak = cx.entity().downgrade();
                                        let units = [Some(Unit::Words), Some(Unit::Letters), None];
                                        crate::ui::button::icon_segmented(
                                            "diff-words",
                                            vec![
                                                IconSegment {
                                                    icon: icons::HIGHLIGHT_WORDS,
                                                    tip: s::HIGHLIGHT_WORDS_TIP.into(),
                                                    chosen: words == units[0],
                                                },
                                                IconSegment {
                                                    icon: icons::HIGHLIGHT_LETTERS,
                                                    tip: s::HIGHLIGHT_LETTERS_TIP.into(),
                                                    chosen: words == units[1],
                                                },
                                                IconSegment {
                                                    icon: icons::HIGHLIGHT_LINES,
                                                    tip: s::HIGHLIGHT_LINES_TIP.into(),
                                                    chosen: words == units[2],
                                                },
                                            ],
                                            move |i, _, cx| {
                                                let _ = weak.update(cx, |this, cx| {
                                                    this.set_word_highlight(units[i], cx)
                                                });
                                            },
                                            theme.border,
                                        )
                                    })
                                    .child(crate::ui::toolbar::pointer(
                                        crate::ui::button::icon(
                                            "diff-wrap",
                                            icons::WRAP_LINES,
                                            s::WRAP_LINES_TIP,
                                            self.diff_wrap.on,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_wrap(cx)
                                        })),
                                        true,
                                    ))
                                    .child(crate::ui::toolbar::pointer(
                                        crate::ui::button::icon(
                                            "diff-ws",
                                            icons::IGNORE_WHITESPACE,
                                            s::IGNORE_WHITESPACE_NAMED_TIP,
                                            ws.all,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_ignore_whitespace(cx)
                                        })),
                                        true,
                                    ))
                                    .child({
                                        let weak = cx.entity().downgrade();
                                        crate::ui::toolbar::pointer(
                                            crate::ui::button::icon(
                                                "diff-ws-more",
                                                icons::WHITESPACE_MORE,
                                                s::WHITESPACE_MORE_TIP,
                                                ws.space_change || ws.blank_lines || ws.cr_at_eol,
                                            )
                                            .dropdown_menu(crate::ui::menus::full(
                                                move |menu: PopupMenu, _, _| {
                                                    let item = |label: &'static str,
                                                                on: bool,
                                                                f: fn(&mut crate::git::diff::Whitespace, bool)| {
                                                        let weak = weak.clone();
                                                        PopupMenuItem::new(label).checked(on).on_click(
                                                            move |_, _, cx| {
                                                                let _ = weak.update(cx, |this, cx| {
                                                                    this.set_diff_ws(move |w| f(w, !on), cx)
                                                                });
                                                            },
                                                        )
                                                    };
                                                    menu.item(item(s::IGNORE_SPACE_CHANGE.get(), ws.space_change, |w, v| w.space_change = v))
                                                        .item(item(s::IGNORE_BLANK_LINES.get(), ws.blank_lines, |w, v| w.blank_lines = v))
                                                        .item(item(s::IGNORE_CR_AT_EOL.get(), ws.cr_at_eol, |w, v| w.cr_at_eol = v))
                                                },
                                            )),
                                            true,
                                        )
                                    })
                                    .when(
                                        crate::app::file_preview::text::text_kind(source.path())
                                            .is_some(),
                                        |d| {
                                            let on = self.diff_rendered;
                                            d.child(crate::ui::toolbar::pointer(
                                                crate::ui::button::icon(
                                                    "diff-rendered",
                                                    icons::VIEW,
                                                    if on {
                                                        s::DIFF_SHOW_CHANGES_TIP
                                                    } else {
                                                        s::DIFF_RENDERED_TIP
                                                    },
                                                    on,
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.toggle_rendered(cx)
                                                })),
                                                true,
                                            ))
                                        },
                                    )
                                    .child(crate::ui::toolbar::pointer(
                                        crate::ui::button::icon(
                                            "diff-whole",
                                            icons::WHOLE_FILE,
                                            if whole {
                                                s::DIFF_CHANGES_ONLY_TIP
                                            } else {
                                                s::DIFF_WHOLE_FILE_TIP
                                            },
                                            whole,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.toggle_whole_file(cx)
                                            }),
                                        ),
                                        true,
                                    ))
                                    .when(!matches!(source, PatchSource::Blob { .. }), |d| {
                                        let path = source.path().to_string();
                                        d.child(crate::ui::toolbar::pointer(
                                            crate::ui::button::icon(
                                                "diff-edit",
                                                icons::EDIT,
                                                s::EDIT_FILE_TIP,
                                                false,
                                            )
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                this.edit_file(path.clone(), w, cx)
                                            })),
                                            true,
                                        ))
                                    })
                                    .child(crate::ui::toolbar::pointer(
                                        crate::ui::button::icon(
                                            "diff-find",
                                            icons::FIND,
                                            s::CMD_FIND_IN_DIFF,
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, w, cx| {
                                                this.open_diff_find(w, cx)
                                            }),
                                        ),
                                        true,
                                    )),
                            )
                            .children({
                                let off = -f32::from(self.diff_head_h.offset().x);
                                let max = f32::from(self.diff_head_h.max_offset().x);
                                crate::ui::edges::shades(off > 0.5, off < max - 0.5, &theme)
                            }),
                    )
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::icon("diff-close", icons::CLOSE, s::DIFF_CLOSE_TIP, false)
                        .on_click(cx.listener(|this, _, _, cx| this.close_diff(cx))),
                        true,
                    )),
            )
            .children(find_bar)
            .children(self.render_hunk_bar(cx))
            .children(extra.map(|e| {
                // The preview keeps its own height and scrolls: in a flex column it was squeezed
                // by the diff text below it, and its pictures spilled over the slider. With the
                // text hidden it fills the pane; with text it stops at a share of the pane.
                div()
                    .relative()
                    .min_h_0()
                    .map(|d| if hide_text { d.flex_1() } else { d.flex_none().max_h(relative(0.6)) })
                    .child(
                        div()
                            .id("diff-extra")
                            .size_full()
                            .track_scroll(&self.diff_extra_scroll)
                            .overflow_y_scroll()
                            .child(e),
                    )
                    .vertical_scrollbar(&self.diff_extra_scroll)
            }))
            .when(!hide_text || self.diff_error.is_some(), |d| d.child({
                let rows = if let Some(r) = self.render_rendered(cx) {
                    Some(r)
                } else if self.diff_error.is_none() && !hide_text {
                    self.render_diff_rows(window, cx)
                } else {
                    None
                };
                div().flex_1().min_h_0().child(match (&self.diff_error, rows) {
                    (Some(e), _) => crate::ui::pattern::error(e.clone(), cx).into_any_element(),
                    (None, Some(rows)) => rows,
                    (None, None) if self.diff_loading => {
                        crate::ui::pattern::loading(s::LOADING, cx).into_any_element()
                    }
                    (None, None) => div()
                        .p_3()
                        .text_color(theme.muted_foreground)
                        .when(!hide_text, |d| d.child(s::NO_DIFF))
                        .into_any_element(),
                })
            }))
    }

    /// Opens a row of a file list: a conflict in the conflict editor, any other as a diff.
    pub(in crate::ui::tab) fn open_file_row(
        &mut self,
        kind: ListKind,
        source: PatchSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (source, kind) {
            (PatchSource::Unstaged { path }, ListKind::Conflicted) => {
                self.open_conflict(path, window, cx)
            }
            (source, _) => self.open_diff(source, cx),
        }
    }

    /// A clickable file list, as paths or as a folder tree. Each entry: (badge, path, source).
    pub(in crate::ui::tab) fn file_rows(
        &self,
        id: &'static str,
        kind: ListKind,
        mut entries: Vec<(String, String, PatchSource)>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let descending = self.settings.files_descending;
        if descending {
            entries.sort_by(|a, b| b.1.cmp(&a.1));
        }
        let theme = cx.theme().clone();
        let open = self.diff_open.clone();
        let hovered = self.hovered_row;
        let row = |key: usize,
                   depth: usize,
                   badge: String,
                   label: String,
                   source: PatchSource,
                   cx: &mut Context<Self>| {
            let active = open.as_ref() == Some(&source);
            self.shown_files.borrow_mut().push((kind, source.clone()));
            let path = source.path().to_string();
            let action = if hovered == Some((id, key)) {
                self.row_action(kind, path.clone(), key, cx)
            } else {
                None
            };
            let path_for_marks = path.clone();
            let menu = self.file_menu(kind, path, cx);
            div()
                .id((id, key))
                .flex()
                // The hover Stage / Unstage / Resolve button must not make the row taller.
                .min_h(rems(crate::ui::layout::ROW_BUTTON_H))
                .items_center()
                .gap_2()
                .px_1()
                .pl(px(4. + depth as f32 * 14.))
                .radius_row()
                .cursor_pointer()
                .when(active, |d| d.bg(theme.list_active))
                .when(!active, |d| d.hover(|s| s.bg(theme.list_hover)))
                .child(super::status::mark(&badge, &theme))
                .children(file_label(id, key, label, &theme))
                .children(self.lfs_marks(&path_for_marks, key, cx))
                .children(action)
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if *over {
                        this.hovered_row = Some((id, key));
                    } else if this.hovered_row == Some((id, key)) {
                        this.hovered_row = None;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_file_row(kind, source.clone(), window, cx)
                }))
                .context_menu(crate::ui::menus::full(menu))
                .into_any_element()
        };
        if !self.tree_view && id != "afile" {
            return entries
                .into_iter()
                .enumerate()
                .map(|(i, (b, p, src))| row(i, 0, b, p, src, cx))
                .collect();
        }
        let rows = file_tree::build_in(entries.iter().map(|(_, p, _)| p.as_str()), descending);
        let active = open.as_ref().map(|s| format!("{}/", s.path()));
        // Folders start closed; one the user has not touched opens when it holds the open file.
        let is_open = |p: &str| match self.open_folders.get(&(id, p.to_string())) {
            Some(open) => *open,
            None => active
                .as_deref()
                .is_some_and(|a| a.starts_with(&format!("{p}/"))),
        };
        file_tree::visible(&rows, is_open)
            .into_iter()
            .map(|key| match rows[key].clone() {
                TreeRow::Folder { depth, name, path } => {
                    let opened = is_open(&path);
                    let mut counts = status::Counts::default();
                    let under = file_tree::files_under(&rows, key);
                    for i in &under {
                        counts.add(&entries[*i].0);
                    }
                    let total = under.len();
                    let toggle_path = path.clone();
                    let files = under.iter().map(|i| entries[*i].1.clone()).collect();
                    let folder = super::staging::folder::FolderOf { kind, path, files };
                    let action = self.folder_action(id, key, &folder, cx);
                    div()
                        .id((id, key))
                        .flex()
                        .min_h(rems(crate::ui::layout::ROW_BUTTON_H))
                        .items_center()
                        .gap_1()
                        .pr_1()
                        .pl(px(4. + depth as f32 * 14.))
                        .radius_row()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.list_hover))
                        .child(
                            crate::ui::icons::inline(if opened {
                                crate::ui::icons::DISCLOSURE_OPEN
                            } else {
                                crate::ui::icons::DISCLOSURE_CLOSED
                            })
                            .text_color(theme.muted_foreground),
                        )
                        .child(
                            crate::ui::icons::row(crate::ui::icons::FOLDER)
                                .text_color(theme.muted_foreground),
                        )
                        .child(clip(SharedString::from(format!("{id}-dir-{key}")), name).flex_1())
                        .when(!opened && counts.total() > 0, |d| {
                            d.children(counts.chips(&theme))
                        })
                        .when(!opened && counts.total() == 0, |d| {
                            d.child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(total.to_string()),
                            )
                        })
                        .children(action)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let key = (id, toggle_path.clone());
                            this.open_folders.insert(key, !opened);
                            cx.notify();
                        }))
                        .context_menu(crate::ui::menus::full(self.folder_menu(folder, cx)))
                        .into_any_element()
                }
                TreeRow::File { depth, name, index } => {
                    let (b, _, src) = entries[index].clone();
                    row(key, depth + 1, b, name, src, cx)
                }
            })
            .collect()
    }
}
