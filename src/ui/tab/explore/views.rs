//! The views that replace the graph: file history, blame, compare and browse.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    pub(in crate::ui::tab) fn render_explore(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let with_diff = self.diff_open.is_some();
        let (title, body, extra) = match self.explore.as_ref().expect("explore open") {
            Explore::History { path, .. } => (
                format!("{} {path}", s::HISTORY_OF),
                self.render_history_list(cx),
                None,
            ),
            Explore::Blame {
                rev,
                path,
                ignore_ws,
                ..
            } => {
                let (rev, path, ws) = (rev.clone(), path.clone(), *ignore_ws);
                let at = rev.as_deref().map_or(s::WORKING_COPY.to_string(), short);
                let edit_path = path.clone();
                let toggle = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::icon(
                            "blame-edit",
                            crate::ui::icons::EDIT,
                            s::EDIT_FILE_TIP,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.edit_file(edit_path.clone(), w, cx)
                        })),
                        true,
                    ))
                    .child(
                        crate::ui::button::choice("blame-ws", ws, crate::ui::button::Size::Regular)
                            .label(s::IGNORE_WHITESPACE)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_blame(rev.clone(), path.clone(), !ws, cx)
                            })),
                    )
                    .into_any_element();
                (
                    format!(
                        "{} {} {} {at}",
                        s::BLAME_OF,
                        match self.explore.as_ref() {
                            Some(Explore::Blame { path, .. }) => path.clone(),
                            _ => String::new(),
                        },
                        s::AT
                    ),
                    self.render_blame(cx),
                    Some(toggle),
                )
            }
            Explore::Browse { rev, .. } => (
                format!("{} {}", s::BROWSE_AT, self.rev_name(rev)),
                self.render_browse(cx),
                None,
            ),
            Explore::Compare { a, b, .. } => {
                let (a2, b2) = (a.clone(), b.clone());
                let swap =
                    crate::ui::button::secondary("compare-swap", crate::ui::button::Size::Regular)
                        .label(s::SWAP)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_compare(b2.clone(), a2.clone(), cx)
                        }))
                        .into_any_element();
                (
                    format!("{} ↔ {}", self.rev_name(a), self.rev_name(b)),
                    self.render_compare(cx),
                    Some(swap),
                )
            }
        };
        div()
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
                    .flex_none()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        clip("explore-title", title)
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .children(extra)
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::icon(
                            "explore-close",
                            crate::ui::icons::CLOSE,
                            s::CLOSE,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.explore = None;
                            this.close_diff(cx);
                            cx.notify();
                        })),
                        true,
                    )),
            )
            .child(
                div()
                    .id("explore-body")
                    .when(with_diff, |d| {
                        d.h(px(crate::ui::layout::EXPLORE_LIST_HEIGHT)).flex_none()
                    })
                    .when(!with_diff, |d| d.flex_1().min_h_0())
                    .overflow_hidden()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(body),
            )
            .when(with_diff, |d| {
                d.child(div().flex_1().min_h_0().flex().child(self.render_diff(cx)))
            })
            .into_any_element()
    }

    /// One commit row in the explore lists: picture, short id, subject, author, date.
    pub(in crate::ui::tab) fn commit_line(
        &self,
        id: impl Into<ElementId>,
        c: &crate::git::log::Commit,
        note: Option<String>,
        active: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme().clone();
        let id: ElementId = id.into();
        let key = format!("{id:?}");
        div()
            .id(id)
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .h(px(super::row_height(cx.theme())))
            .overflow_hidden()
            .cursor_pointer()
            .when(active, |d| d.bg(theme.list_active))
            .when(!active, |d| d.hover(|s| s.bg(theme.list_hover)))
            .child(avatar_face(
                self.avatars.get(&c.author_email),
                &c.author_name,
                px(16.),
                &theme,
            ))
            .child(
                div()
                    .flex_none()
                    .w(px(64.))
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(short(&c.id)),
            )
            .child(
                clip(SharedString::from(format!("{key}-s")), c.subject.clone())
                    .flex_1()
                    .min_w(px(80.)),
            )
            .children(note.map(|n| {
                clip(SharedString::from(format!("{key}-n")), n)
                    .flex_shrink(1.)
                    .max_w(px(220.))
                    .text_xs()
                    .text_color(theme.info)
            }))
            .child(
                clip(
                    SharedString::from(format!("{key}-a")),
                    c.author_name.clone(),
                )
                .flex_shrink(1.)
                .w(px(110.))
                .text_color(theme.muted_foreground),
            )
            .child(
                clip(
                    SharedString::from(format!("{key}-d")),
                    time::relative(c.author_time, time::now()),
                )
                .flex_shrink(1.)
                .w(px(96.))
                .text_color(theme.muted_foreground),
            )
    }

    pub(in crate::ui::tab) fn render_browse(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(Explore::Browse { rev, files }) = self.explore.as_ref() else {
            return div().into_any_element();
        };
        let list = match files {
            None => return crate::ui::pattern::loading(s::LOADING, cx).into_any_element(),
            Some(Err(e)) => return self.message_line(e, cx),
            Some(Ok(list)) if list.is_empty() => return self.message_line(s::NO_FILES, cx),
            Some(Ok(list)) => Rc::new(list.clone()),
        };
        let rev = rev.clone();
        let open = self.diff_open.clone();
        uniform_list(
            "browse",
            list.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let theme = cx.theme().clone();
                range
                    .map(|i| {
                        let source = PatchSource::Blob {
                            rev: rev.clone(),
                            path: list[i].clone(),
                        };
                        let active = open.as_ref() == Some(&source);
                        let items = this.file_explore_items(Some(rev.clone()), &list[i], false, cx);
                        div()
                            .id(("browse", i))
                            .flex()
                            .items_center()
                            .h(px(super::row_height(cx.theme())))
                            .px_3()
                            .cursor_pointer()
                            .when(active, |d| d.bg(theme.list_active))
                            .hover(|d| d.bg(theme.list_hover))
                            .child(clip(("browse-path", i), list[i].clone()).flex_1())
                            .on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.open_diff(source.clone(), cx)
                                }),
                            )
                            .context_menu(crate::ui::menus::full(move |menu, _, _| items(menu)))
                            .into_any_element()
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .size_full()
        .into_any_element()
    }

    pub(in crate::ui::tab) fn render_history_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(Explore::History {
            items, selected, ..
        }) = self.explore.as_ref()
        else {
            return div().into_any_element();
        };
        let list = match items {
            None => return crate::ui::pattern::loading(s::LOADING, cx).into_any_element(),
            Some(Err(e)) => return self.message_line(e, cx),
            Some(Ok(list)) if list.is_empty() => return self.message_line(s::NO_HISTORY, cx),
            Some(Ok(list)) => list.clone(),
        };
        let selected = *selected;
        let count = list.len();
        let list = Rc::new(list);
        uniform_list(
            "file-history",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|i| {
                        let fc = &list[i];
                        let note = fc
                            .file
                            .old_path
                            .as_ref()
                            .map(|old| format!("{old} → {}", fc.file.path));
                        let (id, file) = (fc.commit.id.clone(), fc.file.clone());
                        let menu_id = id.clone();
                        let path = fc.file.path.clone();
                        let gone = fc.file.status == 'D';
                        let items = this.file_explore_items(Some(id.clone()), &path, gone, cx);
                        let weak = cx.entity().downgrade();
                        this.commit_line(("fh", i), &fc.commit, note, selected == Some(i), cx)
                            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                                if e.click_count() == 2 {
                                    this.jump_to_commit(id.clone(), true, cx);
                                    return;
                                }
                                if let Some(Explore::History { selected, .. }) =
                                    this.explore.as_mut()
                                {
                                    *selected = Some(i);
                                }
                                this.open_diff(
                                    PatchSource::Commit {
                                        id: id.clone(),
                                        file: file.clone(),
                                    },
                                    cx,
                                );
                            }))
                            .context_menu(crate::ui::menus::full(move |menu, _, _| {
                                let w = weak.clone();
                                let id = menu_id.clone();
                                items(menu.item(crate::ui::menus::item(s::SHOW_IN_GRAPH).on_click(
                                    move |_, _, cx| {
                                        let _ = w.update(cx, |t, cx| {
                                            t.jump_to_commit(id.clone(), true, cx)
                                        });
                                    },
                                )))
                            }))
                            .into_any_element()
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .size_full()
        .into_any_element()
    }

    pub(in crate::ui::tab) fn render_blame(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(Explore::Blame {
            blame,
            path,
            colours,
            ..
        }) = self.explore.as_ref()
        else {
            return div().into_any_element();
        };
        let b = match blame {
            None => return crate::ui::pattern::loading(s::LOADING, cx).into_any_element(),
            Some(Err(e)) => return self.message_line(e, cx),
            Some(Ok(b)) => Rc::new(b.clone()),
        };
        let path = path.clone();
        let colours = colours.clone();
        let github = self.repo.as_ref().and_then(|s| s.github_repo.clone());
        // Age shading: the newest commit in the file is the strongest.
        let (oldest, newest) = b.commits.iter().fold((i64::MAX, i64::MIN), |(lo, hi), c| {
            (lo.min(c.author_time), hi.max(c.author_time))
        });
        let count = b.lines.len();
        uniform_list(
            "blame",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let theme = cx.theme().clone();
                let show_unusual = this.settings.show_unusual_chars;
                range
                    .map(|i| {
                        let line = &b.lines[i];
                        let c = &b.commits[line.commit];
                        let first = i == 0 || b.lines[i - 1].commit != line.commit;
                        let age = if newest > oldest {
                            (c.author_time - oldest) as f32 / (newest - oldest) as f32
                        } else {
                            1.
                        };
                        let tip = format!(
                            "{}\n{} · {}{}",
                            c.summary,
                            c.author,
                            time::relative(c.author_time, time::now()),
                            if c.boundary {
                                format!("\n{}", s::BOUNDARY_TIP)
                            } else {
                                String::new()
                            }
                        );
                        let id = c.id.clone();
                        let info = div()
                            .id(("blame-info", i))
                            .flex_none()
                            .w(px(260.))
                            .h_full()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .overflow_hidden()
                            .cursor_pointer()
                            .hover(|d| d.bg(theme.list_hover))
                            .when(first, |d| {
                                d.child(avatar_face(
                                    this.avatars.get(&c.author_mail),
                                    &c.author,
                                    px(16.),
                                    &theme,
                                ))
                                .child(
                                    div()
                                        .flex_none()
                                        .font_family(theme.mono_font_family.clone())
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(format!(
                                            "{}{}",
                                            if c.boundary { "^" } else { "" },
                                            short(&c.id)
                                        )),
                                )
                                .child(
                                    clip_with_tip(
                                        ("blame-date", i),
                                        time::relative(c.author_time, time::now()),
                                        tip.clone(),
                                    )
                                    .flex_1()
                                    .text_xs()
                                    .text_color(theme.muted_foreground),
                                )
                            })
                            .tooltip(crate::ui::menus::tip(tip.clone()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.jump_to_commit(id.clone(), true, cx)
                            }));
                        let link = github
                            .as_ref()
                            .map(|g| github_file_url(g, &c.id, &c.filename, Some(line.orig_line)));
                        div()
                            .id(("blame-row", i))
                            .map(crate::ui::size::dense_row)
                            .w_full()
                            .flex()
                            .items_center()
                            .overflow_hidden()
                            .when(first && i > 0, |d| {
                                d.border_t_1().border_color(theme.border)
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(3.))
                                    .h_full()
                                    .bg(theme.chart_2.opacity(0.15 + 0.85 * age)),
                            )
                            .child(info)
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(48.))
                                    .pr_2()
                                    .text_right()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(line.line.to_string()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_xs()
                                    .child(crate::ui::unusual::line(
                                        format!("blame-u-{i}"),
                                        line.text.replace('\t', "    ").into(),
                                        syntax_styles(
                                            &line.text,
                                            colours.as_ref().and_then(|c| c.get(i)),
                                            &theme,
                                        ),
                                        show_unusual,
                                        cx,
                                    )),
                            )
                            .context_menu(crate::ui::menus::full({
                                let path = path.clone();
                                let line_no = line.line;
                                let link = link.clone();
                                let weak = cx.entity().downgrade();
                                let id = c.id.clone();
                                move |menu, _, _| {
                                    let (w, id, p) = (weak.clone(), id.clone(), path.clone());
                                    let w2 = weak.clone();
                                    let id2 = id.clone();
                                    let menu = menu
                                        .item(crate::ui::menus::item(s::SHOW_IN_GRAPH).on_click(
                                            move |_, _, cx| {
                                                let _ = w.update(cx, |t, cx| {
                                                    t.jump_to_commit(id.clone(), true, cx)
                                                });
                                            },
                                        ))
                                        .item(
                                            crate::ui::menus::item(s::CMD_WHAT_HAPPENED).on_click(
                                                {
                                                    let (p, w4) = (p.clone(), weak.clone());
                                                    move |_, w, cx| {
                                                        let _ = w4.update(cx, |t, cx| {
                                                            t.what_happened(
                                                                p.clone(),
                                                                line_no,
                                                                w,
                                                                cx,
                                                            )
                                                        });
                                                    }
                                                },
                                            ),
                                        )
                                        .item(crate::ui::menus::item(s::FILE_HISTORY).on_click({
                                            let p = p.clone();
                                            move |_, _, cx| {
                                                let _ = w2.update(cx, |t, cx| {
                                                    t.open_file_history(p.clone(), cx)
                                                });
                                            }
                                        }))
                                        .item(crate::ui::menus::item(s::EDIT_FILE).on_click({
                                            let w3 = weak.clone();
                                            move |_, w, cx| {
                                                let _ = w3.update(cx, |t, cx| {
                                                    t.edit_file(p.clone(), w, cx)
                                                });
                                            }
                                        }))
                                        .item(crate::ui::menus::item(s::COPY_SHA).on_click(
                                            move |_, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    id2.clone(),
                                                ))
                                            },
                                        ));
                                    match link.clone() {
                                        Some(l) => menu.item(
                                            crate::ui::menus::item(s::COPY_LINE_LINK).on_click(
                                                move |_, _, cx| {
                                                    cx.write_to_clipboard(
                                                        ClipboardItem::new_string(l.clone()),
                                                    )
                                                },
                                            ),
                                        ),
                                        None => menu.item(
                                            crate::ui::menus::item(s::COPY_LINE_LINK)
                                                .disabled(true),
                                        ),
                                    }
                                }
                            }))
                            .into_any_element()
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .size_full()
        .into_any_element()
    }

    pub(in crate::ui::tab) fn render_compare(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(Explore::Compare { a, b, result }) = self.explore.as_ref() else {
            return div().into_any_element();
        };
        let c = match result {
            None => return crate::ui::pattern::loading(s::LOADING, cx).into_any_element(),
            Some(Err(e)) => return self.message_line(e, cx),
            Some(Ok(c)) => c.clone(),
        };
        let (a, b) = (a.clone(), b.clone());
        let (an, bn) = (self.rev_name(&a), self.rev_name(&b));
        let open = self.diff_open.clone();
        let heading = |t: String| {
            div()
                .px_3()
                .pt_2()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(t)
        };
        let mut pane = div()
            .id("compare-scroll")
            .size_full()
            .overflow_y_scrollbar()
            .flex()
            .flex_col()
            .child(heading(format!("{} ({})", s::FILES_DIFFER, c.files.len())));
        if c.files.is_empty() {
            pane = pane.child(self.message_line(s::SAME_REVISIONS, cx));
        }
        for (i, f) in c.files.iter().enumerate() {
            let source = PatchSource::Between {
                from: a.clone(),
                to: b.clone(),
                file: f.clone(),
            };
            let active = open.as_ref() == Some(&source);
            let label = match &f.old_path {
                Some(old) => format!("{old} → {}", f.path),
                None => f.path.clone(),
            };
            let items = self.file_explore_items(Some(b.clone()), &f.path, f.status == 'D', cx);
            pane = pane.child(
                div()
                    .id(("cmp-file", i))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .cursor_pointer()
                    .when(active, |d| d.bg(theme.list_active))
                    .when(!active, |d| d.hover(|s| s.bg(theme.list_hover)))
                    .child(crate::ui::status::mark(&f.status.to_string(), &theme))
                    .child(clip(("cmp-file-label", i), label).flex_1())
                    .on_click(cx.listener(move |this, _, _, cx| this.open_diff(source.clone(), cx)))
                    .context_menu(crate::ui::menus::full(move |menu, _, _| items(menu))),
            );
        }
        for (side, name, list, total) in [
            ("a", &an, &c.only_a, c.count_a),
            ("b", &bn, &c.only_b, c.count_b),
        ] {
            let more = if total > list.len() {
                format!(", {} {}", s::LIMITED_TO, list.len())
            } else {
                String::new()
            };
            pane = pane.child(heading(format!("{} {name} ({total}{more})", s::ONLY_IN)));
            for (i, commit) in list.iter().enumerate() {
                let id = commit.id.clone();
                pane =
                    pane.child(
                        self.commit_line(
                            SharedString::from(format!("cmp-{side}-{i}")),
                            commit,
                            None,
                            false,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.jump_to_commit(id.clone(), true, cx)
                        })),
                    );
            }
        }
        pane.into_any_element()
    }

    /// A commit message with its web addresses, commit ids and `#n` clickable.
    pub(in crate::ui::tab) fn render_message(
        &self,
        id: &str,
        text: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let found = links::find(text);
        let github = self.repo.as_ref().and_then(|s| s.github_repo.clone());
        // `AB#n` opens the work item when origin is on Azure DevOps.
        let boards = self
            .repo
            .as_ref()
            .filter(|s| s.forge.kind == crate::forge::ForgeKind::AzureDevOps)
            .and_then(|s| {
                crate::forge::azure::args::AzRepo::new(s.forge.host.as_deref(), &s.forge.repo)
            });
        let found: Vec<_> = found
            .into_iter()
            .filter(|(_, l)| match l {
                Link::Issue(_) => github.is_some(),
                Link::WorkItem(_) => boards.is_some(),
                _ => true,
            })
            .collect();
        let highlight = HighlightStyle {
            color: Some(theme.link),
            underline: Some(UnderlineStyle {
                thickness: px(1.),
                color: Some(theme.link),
                wavy: false,
            }),
            ..Default::default()
        };
        let ranges: Vec<std::ops::Range<usize>> = found.iter().map(|(r, _)| r.clone()).collect();
        let styled = StyledText::new(text.to_string())
            .with_highlights(ranges.iter().map(|r| (r.clone(), highlight)));
        let weak = cx.entity().downgrade();
        let targets: Vec<Link> = found.into_iter().map(|(_, l)| l).collect();
        div()
            .min_w_0()
            .overflow_hidden()
            .child(
                InteractiveText::new(SharedString::from(format!("msg-{id}")), styled).on_click(
                    ranges,
                    move |ix, _, cx| match &targets[ix] {
                        Link::Url(u) => cx.open_url(u),
                        Link::Issue(n) => {
                            if let Some(g) = &github {
                                cx.open_url(&links::issue_url(g, *n))
                            }
                        }
                        Link::WorkItem(n) => {
                            if let Some(b) = &boards {
                                cx.open_url(&b.work_item_url(*n))
                            }
                        }
                        Link::Commit(c) => {
                            let c = c.clone();
                            let _ = weak.update(cx, |t, cx| t.jump_to_rev(c, cx));
                        }
                    },
                ),
            )
            .into_any_element()
    }
}

/// A line's syntax colours as text styles, its tabs shown as four spaces.
fn syntax_styles(
    raw: &str,
    spans: Option<&crate::app::syntax::LineSpans>,
    theme: &gpui_kit::component::Theme,
) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    let Some(spans) = spans else {
        return Vec::new();
    };
    let syntax = &theme.highlight_theme.style.syntax;
    crate::app::syntax::expand_tabs(raw, spans, 4)
        .into_iter()
        .filter_map(|(r, name)| Some((r, syntax.style(name)?)))
        .collect()
}
