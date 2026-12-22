//! The right panel for a commit, and the command log.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    pub(in crate::ui::tab) fn render_detail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let pane = div()
            .id("detail")
            .on_hover(Self::closes_label_stack(cx))
            .key_context("Files")
            .track_focus(&self.files_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| window_focus(w, &this.files_focus, cx)),
            )
            .w(px(self.panels.detail))
            .flex_none()
            .h_full()
            .overflow_y_scrollbar()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .border_l_1()
            .border_color(theme.border);
        // While a commit is shown and the working tree has changes, one line says so with a way
        // back to them (maintainer, 2026-12-18).
        let in_flight = state.status.as_ref().map_or(0, |s| s.files.len());
        let pane = pane.when(
            state.selected_commit().is_some() && !state.wip_hidden() && in_flight > 0,
            |d| {
                d.child(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Info, cx)
                        // Edge to edge across the top of the panel: out past its padding.
                        .mx(rems(-0.75))
                        .mt(rems(-0.75))
                        .rounded_none()
                        .child(div().flex_1().min_w_0().child(format!(
                            "{in_flight} {}",
                            if in_flight == 1 {
                                s::WD_CHANGES_ONE
                            } else {
                                s::WD_CHANGES_MANY
                            }
                        )))
                        .child(crate::ui::toolbar::pointer(
                            crate::ui::button::secondary("wd-view", crate::ui::button::Size::Small)
                                .label(s::WD_VIEW)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.select(Selection::WorkingTree, cx)
                                })),
                            true,
                        )),
                )
            },
        );
        let heading = |t: String| {
            div()
                .pt_2()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(t)
        };
        if let Some(picked) = self.render_picked(cx) {
            return pane.child(picked).into_any_element();
        }
        match state.selected_commit() {
            Some(c) => {
                let id = c.id.clone();
                let comparing = matches!(&state.compare, Some((cid, _)) if *cid == c.id);
                let files: Vec<(String, String, PatchSource)> = match &state.compare {
                    Some((cid, files)) if *cid == c.id => files
                        .iter()
                        .map(|f: &ChangedFile| {
                            (
                                f.status.to_string(),
                                f.path.clone(),
                                PatchSource::Compare {
                                    id: c.id.clone(),
                                    file: f.clone(),
                                },
                            )
                        })
                        .collect(),
                    _ => match &state.commit_files {
                        Some((cid, files)) if *cid == c.id => files
                            .iter()
                            .map(|f: &ChangedFile| {
                                (
                                    f.status.to_string(),
                                    f.path.clone(),
                                    PatchSource::Commit {
                                        id: c.id.clone(),
                                        file: f.clone(),
                                    },
                                )
                            })
                            .collect(),
                        _ => Vec::new(),
                    },
                };
                let all = self.all_files && !comparing;
                let mut all_error = None;
                let files = if all {
                    let changed: HashMap<&str, char> = match &state.commit_files {
                        Some((cid, f)) if *cid == c.id => {
                            f.iter().map(|f| (f.path.as_str(), f.status)).collect()
                        }
                        _ => HashMap::new(),
                    };
                    match &self.all_files_list {
                        Some((cid, Ok(list))) if *cid == c.id => list
                            .iter()
                            .map(|p| {
                                (
                                    changed
                                        .get(p.as_str())
                                        .map(|c| c.to_string())
                                        .unwrap_or_default(),
                                    p.clone(),
                                    PatchSource::Blob {
                                        rev: c.id.clone(),
                                        path: p.clone(),
                                    },
                                )
                            })
                            .collect(),
                        Some((cid, Err(e))) if *cid == c.id => {
                            all_error = Some(e.clone());
                            Vec::new()
                        }
                        _ => Vec::new(),
                    }
                } else {
                    files
                };
                let loading = if all {
                    all_error.is_none()
                        && !matches!(&self.all_files_list, Some((cid, _)) if *cid == c.id)
                } else {
                    !comparing && !matches!(&state.commit_files, Some((cid, _)) if *cid == c.id)
                };
                let count = files.len();
                let rows = self.file_rows(
                    if all { "afile" } else { "cfile" },
                    ListKind::Commit,
                    files,
                    cx,
                );
                let message = match &state.commit_message {
                    Some((mid, m)) if *mid == c.id => {
                        let (subject, body) = m.split_once('\n').unwrap_or((m.as_str(), ""));
                        Some((subject.to_string(), body.trim().to_string()))
                    }
                    _ => None,
                };
                let (subject, body) = message.unwrap_or((c.subject.clone(), String::new()));
                pane.child(
                    // Wraps rather than clips: the whole message is the point of this pane.
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.render_message(&format!("{}s", c.id), &subject, cx)),
                )
                .when(!body.is_empty(), |p| {
                    p.child(div().text_xs().child(self.render_message(
                        &format!("{}b", c.id),
                        &body,
                        cx,
                    )))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(avatar_face(
                            self.avatars.get(&c.author_email),
                            &c.author_name,
                            px(36.),
                            &theme,
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(clip("detail-author", c.author_name.clone()))
                                .child(
                                    clip(
                                        "detail-email",
                                        format!(
                                            "{} · {}",
                                            c.author_email,
                                            time::relative(c.author_time, time::now())
                                        ),
                                    )
                                    .text_xs()
                                    .text_color(theme.muted_foreground),
                                ),
                        ),
                )
                .children(self.render_co_authors(state, &c.id, &theme))
                .children(self.render_signature(&c.id, cx))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .font_family(theme.mono_font_family.clone())
                        .child({
                            // Clicking the id copies it, as the Commit id button does.
                            let full = c.id.clone();
                            div()
                                .id("detail-sha")
                                .cursor_pointer()
                                .hover(|d| d.text_color(theme.foreground))
                                .child(format!("{} {}", s::COMMIT, &c.id[..8]))
                                .tooltip(crate::ui::menus::tip(s::COPY_SHA))
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(full.clone()));
                                })
                        })
                        .child(format!(
                            "{} {}",
                            s::PARENTS,
                            c.parents
                                .iter()
                                .map(|p| p[..8].to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )),
                )
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("copy-sha", crate::ui::button::Size::Regular)
                        .icon(crate::ui::icons::COPY)
                        .label(s::COMMIT_ID_BUTTON)
                        .tooltip(s::COPY_SHA)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
                        }),
                    true,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(heading(format!(
                            "{} ({count})",
                            if comparing {
                                s::COMPARED_WITH_WORKTREE
                            } else if all {
                                s::ALL_FILES
                            } else {
                                s::CHANGED_FILES
                            }
                        )))
                        .when(!all, |d| d.child(self.view_toggle(cx))),
                )
                .when(!comparing, |p| {
                    let weak = cx.entity().downgrade();
                    p.child(crate::ui::button::segmented(
                        "files-scope",
                        vec![
                            crate::ui::button::Segment::new(s::FILES_CHANGED_ONLY, !all),
                            crate::ui::button::Segment::new(s::FILES_ALL, all)
                                .tip(s::FILES_ALL_TIP),
                        ],
                        crate::ui::button::Size::Small,
                        move |i, _, cx| {
                            let _ = weak.update(cx, |this, cx| this.set_all_files(i == 1, cx));
                        },
                    ))
                })
                .when_some(all_error, |p, e| {
                    p.child(div().text_color(theme.danger).child(e))
                })
                .when(comparing, |p| {
                    p.child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary(
                            "end-compare",
                            crate::ui::button::Size::Regular,
                        )
                        .label(s::SHOW_COMMIT_CHANGES)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(st) = this.repo.as_mut() {
                                st.compare = None;
                            }
                            this.close_diff(cx);
                        })),
                        true,
                    ))
                    .when(count == 0, |p| {
                        p.child(
                            div()
                                .text_color(theme.muted_foreground)
                                .child(s::NO_DIFFERENCES),
                        )
                    })
                })
                .when(loading, |p| {
                    p.child(crate::ui::pattern::loading(s::LOADING, cx))
                })
                .children(rows)
                .into_any_element()
            }
            None => div()
                .id("detail")
                .on_hover(Self::closes_label_stack(cx))
                .w(px(self.panels.detail))
                .flex_none()
                .h_full()
                .border_l_1()
                .border_color(theme.border)
                .when(state.repo.bare, |d| {
                    d.p_3()
                        .text_color(theme.muted_foreground)
                        .child(s::BARE_NO_WORK_TREE)
                })
                .when(!state.repo.bare, |d| d.child(self.render_working_tree(cx)))
                .into_any_element(),
        }
    }

    /// The co-authors named in the commit's message (`Co-authored-by:`), each a small face with
    /// their name on hover; nothing when there are none or the message is not read yet.
    fn render_co_authors(
        &self,
        state: &RepoState,
        id: &str,
        theme: &gpui_kit::component::Theme,
    ) -> Option<AnyElement> {
        let message = state
            .commit_message
            .as_ref()
            .filter(|(mid, _)| mid == id)
            .map(|(_, m)| m)?;
        let people = crate::git::trailers::co_authors(message);
        if people.is_empty() {
            return None;
        }
        let faces = people.into_iter().enumerate().map(|(i, p)| {
            div()
                .id(("co-author", i))
                .child(avatar_face(
                    self.avatars.get(&p.email),
                    &p.name,
                    px(22.),
                    theme,
                ))
                .tooltip(crate::ui::menus::tip(format!("{} <{}>", p.name, p.email)))
        });
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(div().mr_1().child(s::CO_AUTHORS))
                .children(faces)
                .into_any_element(),
        )
    }

    pub(in crate::ui::tab) fn render_log(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let entries = self.log.snapshot();
        div()
            .id("command-log")
            .h(px(crate::ui::layout::LOG_HEIGHT))
            .flex_none()
            .border_t_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(format!("{} ({})", s::COMMAND_LOG, entries.len())),
            )
            .child(
                div()
                    .id("command-log-list")
                    .flex_1()
                    .overflow_y_scrollbar()
                    .px_3()
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .children(
                        entries
                            .into_iter()
                            .rev()
                            .take(500)
                            .enumerate()
                            .map(|(i, e)| {
                                let ok = e.exit_code == Some(0);
                                let muted = e.background && ok;
                                let cmd = e.display.clone();
                                div()
                                    .id(("log", i))
                                    .flex()
                                    .flex_col()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.list_hover))
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            cmd.clone(),
                                        ))
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_color(if ok {
                                                        theme.success
                                                    } else {
                                                        theme.danger
                                                    })
                                                    .child(
                                                        e.exit_code
                                                            .map_or("✗".to_string(), |c| {
                                                                c.to_string()
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                div().text_color(theme.muted_foreground).child(
                                                    format!("{:>5}ms", e.duration.as_millis()),
                                                ),
                                            )
                                            .child(
                                                div()
                                                    .when(muted, |d| {
                                                        d.text_color(theme.muted_foreground)
                                                    })
                                                    .child(e.display),
                                            ),
                                    )
                                    .when(!ok && !e.stderr.is_empty(), |d| {
                                        d.child(
                                            div().pl_4().text_color(theme.danger).child(e.stderr),
                                        )
                                    })
                            }),
                    ),
            )
    }
}
