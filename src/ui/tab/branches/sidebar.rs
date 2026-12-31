//! The left panel: its sections, rows, rail and the ref rows' actions.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    /// Whether the left panel section `key` is open (sections start open; closing one is
    /// remembered for the repository).
    pub(in crate::ui::tab) fn section_open(&self, key: &str) -> bool {
        !self.collapsed.contains(key)
    }

    /// Opens or closes a left panel section and remembers it for this repository.
    pub(in crate::ui::tab) fn toggle_section(&mut self, key: &'static str, cx: &mut Context<Self>) {
        if !self.collapsed.remove(key) {
            self.collapsed.insert(key.to_string());
        }
        let list: Vec<String> = self.collapsed.iter().cloned().collect();
        if let Some(root) = self.repo.as_ref().map(|s| s.repo.root.clone()) {
            crate::ui::app_state::update_settings(cx, |st| {
                st.update_repo(&root, |p| {
                    p.collapsed = list;
                    p.collapsed.sort();
                })
            });
        }
        cx.notify();
    }

    /// Opens or closes every left panel section at once (keyboard: the command palette).
    pub(in crate::ui::tab) fn set_all_sections(&mut self, open: bool, cx: &mut Context<Self>) {
        for key in SECTIONS {
            if self.section_open(key) != open {
                self.toggle_section(key, cx);
            }
        }
    }

    /// From the folded rail: opens the panel with only the section `key` open, every other
    /// section closed, so the click lands on what was asked for.
    pub(in crate::ui::tab) fn open_only_section(&mut self, key: &str, cx: &mut Context<Self>) {
        for k in SECTIONS {
            if self.section_open(k) != (k == key) {
                self.toggle_section(k, cx);
            }
        }
        if self.panels.folded {
            self.toggle_sidebar(cx);
        }
    }

    /// A left panel section's header: chevron, icon, title with its count; a click opens or
    /// closes the section. Callers may add buttons on the right.
    pub(in crate::ui::tab) fn section_header(
        &self,
        key: &'static str,
        icon: IconName,
        title: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme().clone();
        let filtering = !self.side_filter_text(cx).is_empty();
        let open = filtering || self.section_open(key);
        div()
            .id(SharedString::from(format!("section-{key}")))
            .flex()
            .items_center()
            .gap_2()
            .mt_2()
            .px_1()
            .map(crate::ui::size::header_row)
            .radius_row()
            .cursor_pointer()
            .hover(|d| d.bg(theme.list_hover))
            .text_color(theme.muted_foreground)
            .child(
                crate::ui::icons::inline(if open {
                    crate::ui::icons::DISCLOSURE_OPEN
                } else {
                    crate::ui::icons::DISCLOSURE_CLOSED
                })
                .text_color(theme.muted_foreground),
            )
            .child(crate::ui::icons::row(icon).text_color(theme.muted_foreground))
            .child({
                // A tooltip only when the title may be cut off: the panel less its padding,
                // chevron, icon and gaps, and room for a header button.
                let avail = self.panels.sidebar - SECTION_HEADER_CHROME;
                let id = SharedString::from(format!("section-t-{key}"));
                let fits = crate::ui::labels::surely_fits(&title, 12., avail);
                if fits {
                    crate::ui::labels::clip_plain(id, title)
                } else {
                    crate::ui::labels::clip(id, title)
                }
                .flex_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
            })
            // Every section is open while filtering: a click would only change what shows after.
            .when(!filtering, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| this.toggle_section(key, cx)))
            })
    }

    /// The left panel: local branches with ahead/behind, each remote with its branches, tags,
    /// then the stash, worktree and GitHub sections. A virtual list (`gpui::list`): only the
    /// rows on screen are built, so 5,000 branches cost what 40 do (plan `performance`, P5).
    pub(in crate::ui::tab) fn render_sidebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        if self.panels.folded {
            return self.render_rail(cx);
        }
        let items = self.side_items(cx);
        let top = self.render_side_top(cx).into_any_element();
        sync_list(&self.side_list, &self.side_rows, &items);
        self.side_rows = Rc::new(items);
        div()
            .id("sidebar")
            .debug_selector(|| "sidebar".into())
            .on_hover(Self::closes_label_stack(cx))
            .w(px(self.panels.sidebar))
            .flex_none()
            .h_full()
            // No padding on the right: the list reaches the edge, where its scrollbar is.
            .pl_2()
            .border_r_1()
            .border_color(theme.sidebar_border)
            .bg(theme.sidebar)
            .flex()
            .flex_col()
            .child(div().flex_none().pr_2().child(top))
            // The box stays put; only the list under it scrolls.
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        list(
                            self.side_list.clone(),
                            // Each row fills the panel's width, as it did in a plain column.
                            cx.processor(|this, ix: usize, _, cx| {
                                div()
                                    .w_full()
                                    // The scrollbar's own strip, kept whether it shows or not so
                                    // folding a section never shifts the rows. Not zoomed, as
                                    // the kit's bar is not.
                                    .pr(gpui_kit::px(crate::ui::layout::SCROLLBAR_W))
                                    .child(
                                        div()
                                            .debug_selector(|| format!("side-item-{ix}"))
                                            .child(this.render_side_item(ix, cx)),
                                    )
                                    .into_any_element()
                            }),
                        )
                        .size_full(),
                    )
                    .vertical_scrollbar(&self.side_list),
            )
            .into_any_element()
    }

    /// What the left panel lists, top to bottom: cheap values, so a refresh can tell which rows
    /// moved without building any of them.
    pub(in crate::ui::tab) fn side_items(&self, cx: &App) -> Vec<SideItem> {
        let filter = self.side_filter_text(cx);
        let filtering = !filter.is_empty();
        let state = self.repo.as_ref().expect("repo open");
        // Stashes and worktrees first, then branches and tags, then the provider's sections
        // and hooks (maintainer, 2026-12-18).
        let mut out = match filtering {
            true => Vec::new(),
            false => vec![SideItem::Tail(TAIL_STASHES), SideItem::Tail(TAIL_WORKTREES)],
        };
        let of = |kind: RefKind| -> Vec<(usize, &Ref)> {
            state
                .refs
                .iter()
                .enumerate()
                .filter(|(_, r)| r.kind == kind && filter::matches(&r.name, &filter))
                .collect()
        };
        // While filtering, a section shows when it has a match, open whatever its fold says.
        let shows = |key: &str, refs: &[(usize, &Ref)]| match filtering {
            true => !refs.is_empty(),
            false => self.section_open(key),
        };
        let refs = of(RefKind::Branch);
        let open = shows("local", &refs);
        if open || !filtering {
            out.push(SideItem::Header("local"));
        }
        if open {
            let names: Vec<&str> = refs.iter().map(|(_, r)| r.name.as_str()).collect();
            self.tree_items(
                ("local", filtering),
                &names,
                0,
                &mut out,
                |i, label, depth| SideItem::Branch {
                    at: refs[i].0,
                    ix: i,
                    label,
                    depth,
                },
            );
        }
        let refs = of(RefKind::Remote);
        let open = shows("remote", &refs);
        if open || !filtering {
            out.push(SideItem::Header("remote"));
        }
        if open {
            for remote in &state.remotes {
                let mine: Vec<(usize, usize, &str)> = refs
                    .iter()
                    .enumerate()
                    .filter_map(|(i, (at, r))| {
                        split_remote(&r.name, &state.remotes)
                            .filter(|(rm, _)| rm == remote)
                            .map(|(_, short)| (i, *at, short))
                    })
                    .collect();
                if filtering && mine.is_empty() {
                    continue;
                }
                out.push(SideItem::RemoteHead(remote.clone()));
                let names: Vec<&str> = mine.iter().map(|m| m.2).collect();
                let section = format!("remote/{remote}");
                self.tree_items(
                    (&section, filtering),
                    &names,
                    1,
                    &mut out,
                    |j, label, depth| SideItem::Remote {
                        at: mine[j].1,
                        ix: mine[j].0,
                        label,
                        depth,
                    },
                );
            }
        }
        let refs = of(RefKind::Tag);
        let open = shows("tags", &refs);
        if open || !filtering {
            out.push(SideItem::Header("tags"));
        }
        if open {
            let names: Vec<&str> = refs.iter().map(|(_, r)| r.name.as_str()).collect();
            self.tree_items(
                ("tags", filtering),
                &names,
                0,
                &mut out,
                |i, label, depth| SideItem::Tag {
                    at: refs[i].0,
                    ix: i,
                    label,
                    depth,
                },
            );
        }
        if filtering {
            if out.is_empty() {
                out.push(SideItem::NoMatch);
            }
            return out;
        }
        out.extend([
            SideItem::Tail(TAIL_ISSUES),
            SideItem::Tail(TAIL_PRS),
            SideItem::Tail(TAIL_ACTIONS),
            SideItem::Tail(TAIL_HOOKS),
        ]);
        out
    }

    /// One row of the left panel, built only when it is on screen.
    pub(in crate::ui::tab) fn render_side_item(
        &mut self,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(item) = self.side_rows.get(ix).cloned() else {
            return div().into_any_element();
        };
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let referred = |at: usize| state.refs.get(at).cloned();
        match item {
            SideItem::NoMatch => div()
                .pt_2()
                .child(crate::ui::pattern::empty(s::SIDE_FILTER_NONE, cx))
                .into_any_element(),
            SideItem::Header(key) => {
                let filter = self.side_filter_text(cx);
                let count = |k| {
                    let of = state.refs_of(k);
                    of.filter(|r| filter::matches(&r.name, &filter)).count()
                };
                let (icon, title) = match key {
                    "local" => (
                        crate::ui::icons::LOCAL,
                        crate::msg!("local-count", count = count(RefKind::Branch)),
                    ),
                    "remote" => (
                        crate::ui::icons::REMOTE,
                        crate::msg!("remote-count", count = state.remotes.len()),
                    ),
                    _ => (
                        crate::ui::icons::TAG,
                        crate::msg!("tags-count", count = count(RefKind::Tag)),
                    ),
                };
                self.section_header(key, icon, title, cx)
                    .when(key == "remote", |d| {
                        d.child(crate::ui::toolbar::pointer(
                            crate::ui::button::ghost("add-remote", crate::ui::button::Size::Small)
                                .icon(crate::ui::icons::ADD_REMOTE)
                                .tooltip(s::CMD_ADD_REMOTE)
                                .disabled(!self.can_act())
                                .on_click(cx.listener(|this, _, w, cx| {
                                    cx.stop_propagation();
                                    this.ask_add_remote(w, cx)
                                })),
                            self.can_act(),
                        ))
                    })
                    .into_any_element()
            }
            SideItem::Folder {
                key,
                name,
                count,
                depth,
            } => self.folder_row(key, name, count, depth, cx),
            SideItem::RemoteHead(remote) => {
                let pics = self.remote_pics();
                let menu = remotes::remote_menu(cx.entity().downgrade(), remote.clone());
                div()
                    .id(SharedString::from(format!("remote-row-{remote}")))
                    .debug_selector(|| format!("remote-row-{remote}"))
                    .radius_row()
                    .hover(|d| d.bg(theme.list_hover))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .pt_1()
                    .text_color(theme.muted_foreground)
                    .child(crate::ui::labels::remote_face(
                        &remote,
                        &pics,
                        px(14.),
                        &theme,
                    ))
                    .child(crate::ui::labels::clip(
                        SharedString::from(format!("remote-head-{remote}")),
                        remote.clone(),
                    ))
                    .context_menu(crate::ui::menus::full(menu))
                    .into_any_element()
            }
            SideItem::Branch {
                at,
                ix,
                label,
                depth,
            } => match referred(at) {
                Some(r) => self.branch_row(ix, r, label, depth, cx).into_any_element(),
                None => div().into_any_element(),
            },
            SideItem::Remote {
                at,
                ix,
                label,
                depth,
            } => match referred(at) {
                Some(r) => self.remote_row(ix, r, label, depth, cx).into_any_element(),
                None => div().into_any_element(),
            },
            SideItem::Tag {
                at,
                ix,
                label,
                depth,
            } => match referred(at) {
                Some(r) => self.tag_row(ix, r, label, depth, cx).into_any_element(),
                None => div().into_any_element(),
            },
            SideItem::Tail(which) => {
                let parts = match which {
                    TAIL_STASHES => self.render_stash_and_hooks(cx).0,
                    TAIL_HOOKS => self.render_stash_and_hooks(cx).1,
                    TAIL_WORKTREES => self.render_worktree_sections(cx),
                    TAIL_ISSUES => self.render_github_sections(cx).1,
                    TAIL_PRS => self.render_github_sections(cx).0,
                    _ => self.render_actions(cx),
                };
                div().flex().flex_col().children(parts).into_any_element()
            }
        }
    }

    /// The folded left panel: one icon per section with its count in the tooltip; any of them
    /// unfolds the panel.
    pub(in crate::ui::tab) fn render_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let count = |k| state.refs_of(k).count();
        // The full panel's order: stashes first (maintainer, 2026-12-18).
        let items = [
            (
                "stashes",
                "rail-stashes",
                crate::ui::icons::STASH,
                s::STASHES,
                state.stashes.len(),
            ),
            (
                "local",
                "rail-local",
                crate::ui::icons::LOCAL,
                s::LOCAL,
                count(RefKind::Branch),
            ),
            (
                "remote",
                "rail-remote",
                crate::ui::icons::REMOTE,
                s::REMOTE,
                state.remotes.len(),
            ),
            (
                "tags",
                "rail-tags",
                crate::ui::icons::TAG,
                s::TAGS,
                count(RefKind::Tag),
            ),
            (
                "prs",
                "rail-prs",
                crate::ui::icons::PULL_REQUEST,
                s::PULL_REQUESTS,
                state.github.prs.len(),
            ),
        ];
        div()
            .id("sidebar")
            .on_hover(Self::closes_label_stack(cx))
            .w(px(self.panels.sidebar))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .pt_1()
            .border_r_1()
            .border_color(theme.sidebar_border)
            .bg(theme.sidebar)
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::ghost("unfold-sidebar", crate::ui::button::Size::Small)
                    .icon(crate::ui::icons::FOLD_PANEL)
                    .tooltip(s::CMD_TOGGLE_SIDEBAR)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                true,
            ))
            .children(items.into_iter().map(|(key, id, icon, label, n)| {
                crate::ui::button::ghost(id, crate::ui::button::Size::Small)
                    .icon(icon)
                    .tooltip(format!("{label} ({n})"))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_only_section(key, cx)))
            }))
            .into_any_element()
    }

    pub(in crate::ui::tab) fn row_base(
        &self,
        id: (&'static str, usize),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        div()
            .id(id)
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .radius_row()
            .cursor_pointer()
            .hover(|d| d.bg(theme.list_hover))
    }

    /// Left panel rows for slash-separated names folded into folders (`app::name_tree`), pushed
    /// onto `out`: folder rows open or close for this session; `leaf` makes the item for each
    /// name, given its index in `names`, its last part and its depth. `indent` adds levels;
    /// `all_open` shows what is in closed folders too (while filtering).
    pub(in crate::ui::tab) fn tree_items(
        &self,
        (section, all_open): (&str, bool),
        names: &[&str],
        indent: usize,
        out: &mut Vec<SideItem>,
        mut leaf: impl FnMut(usize, String, usize) -> SideItem,
    ) {
        // Tags are versions, newest first; everything else goes by name.
        let rows = if section == "tags" {
            use crate::app::version_order::newest_first;
            crate::app::name_tree::build_by(names.iter().copied(), newest_first)
        } else {
            crate::app::name_tree::build(names.iter().copied())
        };
        let key = |path: &str| format!("{section}:{path}");
        let shown = crate::app::name_tree::visible(&rows, |p| {
            all_open || !self.closed_folders.contains(&key(p))
        });
        for i in shown {
            match &rows[i] {
                crate::app::name_tree::NameRow::Folder {
                    depth,
                    name,
                    path,
                    count,
                } => out.push(SideItem::Folder {
                    key: key(path),
                    name: name.clone(),
                    count: *count,
                    depth: indent + depth,
                }),
                crate::app::name_tree::NameRow::Leaf { depth, name, index } => {
                    out.push(leaf(*index, name.clone(), indent + depth));
                }
            }
        }
    }

    /// A name folder's row: chevron, folder icon, name and count; a click opens or closes it.
    pub(in crate::ui::tab) fn folder_row(
        &self,
        k: String,
        name: String,
        count: usize,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let filtering = !self.side_filter_text(cx).is_empty();
        let open = filtering || !self.closed_folders.contains(&k);
        let id = SharedString::from(format!("folder-{k}"));
        div()
            .id(id.clone())
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .pl(px(8. + 12. * depth as f32))
            .radius_row()
            .cursor_pointer()
            .hover(|d| d.bg(theme.list_hover))
            .text_color(theme.muted_foreground)
            .child(crate::ui::icons::inline(if open {
                crate::ui::icons::DISCLOSURE_OPEN
            } else {
                crate::ui::icons::DISCLOSURE_CLOSED
            }))
            .child(crate::ui::icons::inline(crate::ui::icons::FOLDER))
            .child(crate::ui::labels::clip(SharedString::from(format!("{id}-t")), name).flex_1())
            .child(div().flex_none().text_xs().child(count.to_string()))
            .when(!filtering, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    if !this.closed_folders.remove(&k) {
                        this.closed_folders.insert(k.clone());
                    }
                    cx.notify();
                }))
            })
            .into_any_element()
    }

    pub(in crate::ui::tab) fn branch_row(
        &self,
        ix: usize,
        r: Ref,
        label: String,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let track = if r.gone {
            s::GONE.to_string()
        } else {
            let mut t = String::new();
            if r.ahead > 0 {
                t.push_str(&format!("↑{}", r.ahead));
            }
            if r.behind > 0 {
                t.push_str(&format!(" ↓{}", r.behind));
            }
            t.trim().to_string()
        };
        let unpushed = self.repo.as_ref().is_some_and(|st| {
            crate::app::ref_labels::is_unpushed(&r, &st.refs, st.default_remote().as_deref())
        });
        let other_name = self.repo.as_ref().and_then(|st| {
            let up = crate::app::ref_labels::syncs_with_other_name(&r, &st.remotes)?;
            Some(up.to_string())
        });
        let elsewhere = self.repo.as_ref().and_then(|s| {
            let w = s.held_elsewhere(&r.name)?;
            let path = w.path.display();
            Some(if crate::git::worktree::is_main(&s.worktrees, w) {
                let tip = crate::msg!("wt-main-path", path);
                (crate::ui::icons::MAIN_FOLDER, tip)
            } else {
                let tip = crate::msg!("wt-elsewhere-path", path);
                (crate::ui::icons::WORKTREE, tip)
            })
        });
        let is_head = r.is_head;
        let switching = self.switching_to().is_some_and(|to| to == r.name);
        let text = if is_head && !switching {
            format!("● {label}")
        } else {
            label
        };
        let menu = ref_menu(cx.entity().downgrade(), r.clone());
        let activate = r.clone();
        self.row_base(("branch", ix), cx)
            .pl(px(8. + 12. * depth as f32))
            // Bold on the name only: a style on the row passes down into its right-click menu
            // (maintainer, 2026-12-18: the menu came out bold).
            .when(switching, |d| d.child(crate::ui::pattern::spinner(cx)))
            .child(
                crate::ui::labels::clip(("branch-name", ix), text)
                    .flex_1()
                    .when(is_head, |d| d.font_weight(FontWeight::BOLD)),
            )
            .when_some(other_name, |d, up| {
                d.child(
                    div()
                        .id(("other-name", ix))
                        .debug_selector(|| "other-name".into())
                        .flex_none()
                        .child(
                            crate::ui::icons::inline(crate::ui::icons::WARNING)
                                .text_color(theme.warning),
                        )
                        .tooltip(crate::ui::menus::tip(s::other_name_tip(&up))),
                )
            })
            .when(unpushed, |d| {
                d.child(
                    div()
                        .id(("unpushed", ix))
                        .flex_none()
                        .child(
                            crate::ui::icons::inline(crate::ui::icons::UNPUSHED)
                                .text_color(theme.muted_foreground),
                        )
                        .tooltip(crate::ui::menus::tip(s::NOT_PUSHED)),
                )
            })
            .when_some(elsewhere, |d, (icon, tip)| {
                d.child(
                    div()
                        .id(("elsewhere", ix))
                        .flex_none()
                        .child(crate::ui::icons::inline(icon).text_color(theme.muted_foreground))
                        .tooltip(crate::ui::menus::tip(tip.clone())),
                )
            })
            .when(!track.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(track),
                )
            })
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                if e.click_count() == 2 {
                    this.activate_ref(activate.clone(), w, cx);
                }
            }))
            .context_menu(crate::ui::menus::full(menu))
    }

    pub(in crate::ui::tab) fn remote_row(
        &self,
        ix: usize,
        r: Ref,
        short: String,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let menu = ref_menu(cx.entity().downgrade(), r.clone());
        let activate = r.clone();
        self.row_base(("remote", ix), cx)
            .pl(px(8. + 12. * depth as f32))
            .child(crate::ui::labels::clip(("remote-name", ix), short).flex_1())
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                if e.click_count() == 2 {
                    this.activate_ref(activate.clone(), w, cx);
                }
            }))
            .context_menu(crate::ui::menus::full(menu))
    }

    pub(in crate::ui::tab) fn tag_row(
        &self,
        ix: usize,
        r: Ref,
        label: String,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let local_only = self
            .repo
            .as_ref()
            .and_then(|s| s.remote_tags.as_ref())
            .is_some_and(|t| !t.contains(&r.name));
        let menu = ref_menu(cx.entity().downgrade(), r.clone());
        self.row_base(("tag", ix), cx)
            .pl(px(8. + 12. * depth as f32))
            .child(crate::ui::labels::clip(("tag-name", ix), label).flex_1())
            .when(local_only, |d| {
                d.child(
                    div()
                        .id(("local-only", ix))
                        .flex_none()
                        .child(
                            crate::ui::icons::inline(crate::ui::icons::LOCAL_ONLY)
                                .text_color(theme.muted_foreground),
                        )
                        .tooltip(crate::ui::menus::tip(s::LOCAL_ONLY)),
                )
            })
            .context_menu(crate::ui::menus::full(menu))
    }

    /// Double-click on a ref: check out a branch (a remote one as a tracking branch); tags do
    /// nothing, since checking one out detaches HEAD and that asks through the menu.
    pub(in crate::ui::tab) fn activate_ref(
        &mut self,
        r: Ref,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match r.kind {
            RefKind::Branch if !r.is_head => self.checkout_local(r.name, window, cx),
            RefKind::Remote => self.checkout_remote(r.name, window, cx),
            _ => {}
        }
    }

    /// Reads which tags the default remote has (`git ls-remote --tags`, `Mode::Background`), after
    /// a fetch, pull or tag push; never on a timer of its own.
    pub(in crate::ui::tab) fn refresh_remote_tags(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let Some(remote) = state.default_remote() else {
            return;
        };
        let repo = state.repo.clone();
        let root = repo.root.clone();
        cx.spawn(async move |this, cx| {
            let tags = async move { repo.remote_tags(&remote).await }.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.repo.as_mut()
                    && state.repo.root == root
                {
                    match tags {
                        Ok(t) => state.remote_tags = Some(t),
                        Err(e) => tracing::info!("could not list remote tags: {e}"),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
