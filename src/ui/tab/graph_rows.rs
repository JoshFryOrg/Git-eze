//! The graph table: its header, rows, the work-in-progress row and the ref labels cell.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    /// For the panels around the graph (sidebar, details, toolbar, column header): the pointer
    /// entering one closes a row's stacked labels, whose own hover-out is missed on fast moves.
    /// Never put on the graph itself: the open stack blocks the mouse over the graph, so the
    /// graph would read "left", close the stack, and the label under the pointer would reopen
    /// it, again and again (it hung the screen tests, 2026-12-18).
    pub(super) fn closes_label_stack(
        cx: &mut Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        cx.listener(|this, hovered: &bool, _, cx| {
            if *hovered && this.hovered_refs.is_some() && !this.refs_held {
                this.hovered_refs = None;
                cx.notify();
            }
        })
    }

    /// The column headers over the graph: right-click picks the columns, the edges between
    /// headers drag to resize (both remembered).
    pub(in crate::ui::tab) fn render_graph_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let prefs = self.layout_prefs(cx);
        let title = |c: GraphColumn| match c {
            GraphColumn::Refs => s::COL_REFS,
            GraphColumn::Graph => s::COL_GRAPH,
            GraphColumn::Message => s::COL_MESSAGE,
            GraphColumn::Author => s::COL_AUTHOR,
            GraphColumn::Date => s::COL_DATE,
            GraphColumn::Sha => s::COL_SHA,
        };
        let cell = |c: GraphColumn| {
            clip(SharedString::from(format!("col-{c:?}")), title(c))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
        };
        let mut row = div()
            .id("graph-header")
            .on_hover(Self::closes_label_stack(cx))
            .flex_none()
            .w_full()
            .map(crate::ui::size::header_row)
            .flex()
            .items_center()
            .gap_2()
            .pr_3()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .overflow_hidden();
        for c in self.graph_cols.clone() {
            let resizable = c != GraphColumn::Message;
            let width = match c {
                GraphColumn::Refs => prefs.refs_width,
                GraphColumn::Graph => self.graph_width,
                GraphColumn::Author => prefs.author_width,
                GraphColumn::Date => prefs.date_width,
                GraphColumn::Sha => prefs.sha_width,
                GraphColumn::Message => 0.,
            };
            let inner = if c == GraphColumn::Graph
                && (self.graph_mode == layout::GraphMode::Narrow || width < layout::GRAPH_TITLE_MIN)
            {
                div()
                    .id("col-graph-compact")
                    .flex_none()
                    .w(px(width - layout::SPLITTER))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        crate::ui::icons::inline(crate::ui::icons::GRAPH)
                            .text_color(theme.muted_foreground),
                    )
                    .tooltip(crate::ui::menus::tip(s::COL_GRAPH_COMPACT))
                    .into_any_element()
            } else if c == GraphColumn::Message {
                div()
                    .flex_1()
                    .min_w(px(layout::MESSAGE_MIN / 2.))
                    .h_full()
                    .flex()
                    .items_center()
                    .child(cell(c).flex_1())
                    .into_any_element()
            } else {
                // A resizable column's splitter sits beside its title, inside the same width, so
                // the title can never push it out of reach.
                let title_w = if resizable {
                    width - layout::SPLITTER
                } else {
                    width
                };
                div()
                    .flex_none()
                    .w(px(title_w))
                    .h_full()
                    .flex()
                    .items_center()
                    .pl_1()
                    .overflow_hidden()
                    .child(cell(c).flex_1().min_w_0())
                    .into_any_element()
            };
            if resizable {
                row = row.child(div().flex_none().h_full().flex().child(inner).child(
                    self.splitter(
                        SharedString::from(format!("col-split-{c:?}")),
                        layout::Edge::Column(c),
                        width,
                        cx,
                    ),
                ));
            } else {
                row = row.child(inner);
            }
        }
        let weak = cx.entity().downgrade();
        let hidden = prefs.hidden_columns.clone();
        row.context_menu(crate::ui::menus::full(move |mut menu, _, _| {
            menu = menu.label(s::COLUMNS_MENU);
            for c in GraphColumn::ALL {
                if c == GraphColumn::Message {
                    continue;
                }
                let shown = !hidden.contains(&c);
                let weak = weak.clone();
                menu = menu.item(PopupMenuItem::new(title(c)).checked(shown).on_click(
                    move |_, _, cx| {
                        let _ = weak.update(cx, |_, cx| {
                            app_state::update_settings(cx, |s| {
                                let h = &mut s.layout.hidden_columns;
                                if shown {
                                    h.push(c);
                                } else {
                                    h.retain(|x| *x != c);
                                }
                            })
                        });
                    },
                ));
            }
            menu
        }))
        .into_any_element()
    }

    pub(in crate::ui::tab) fn render_graph(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        // Which columns fit: the centre's width is the window's less both side panels.
        let centre = crate::ui::zoom::unzoom(window.viewport_size().width)
            - self.panels.sidebar
            - self.panels.detail
            - layout::SPLITTER * 2.
            - crate::ui::zoom::unzoom(gpui_kit::px(layout::SCROLLBAR_W));
        let lanes = self.repo.as_ref().map_or(1, |s| {
            let rows = s.rows.iter().map(|r| r.width).max().unwrap_or(1);
            // The work-in-progress line may need a lane of its own.
            let wip = s.wip_lane().filter(|_| !s.wip_hidden());
            rows.max(wip.map_or(1, |(_, lane)| lane + 1))
        });
        let prefs = self.layout_prefs(cx);
        self.graph_lanes_width = graph_view::cell_width(lanes);
        (self.graph_width, self.graph_mode) = layout::graph_column(
            self.graph_lanes_width,
            graph_view::cell_width(2),
            prefs.graph_width,
        );
        self.graph_cols = layout::fit_columns(&prefs);
        let table_w = layout::table_width(centre, &self.graph_cols, self.graph_width, &prefs);
        let header = self.render_graph_header(cx);
        let state = self.repo.as_ref().expect("repo open");
        // While the work-in-progress row is hidden the list starts at the first commit.
        let skip = state.wip_offset();
        let count = state.row_count() - skip;
        let footer = if state.loading_page {
            Some(s::LOADING_MORE)
        } else if state.commits.is_empty() && state.status.is_some() {
            Some(s::NO_COMMITS)
        } else if state.status.is_none() {
            Some(s::LOADING)
        } else {
            None
        };
        let error = state.error.clone();
        // While the cache is being written, or just after, a quiet line; the suggestion with its
        // copy button only when the automatic write is off, not allowed here or failed.
        let quiet = match &state.speedup {
            Speedup::Running => Some((s::SPEEDING_UP, theme.muted_foreground)),
            Speedup::Done => Some((s::SPED_UP, theme.green)),
            _ => None,
        };
        let failed = match &state.speedup {
            Speedup::Failed(e) => Some(e.clone()),
            _ => None,
        };
        let suggest = state.suggest_commit_graph
            && matches!(
                state.speedup,
                Speedup::Idle | Speedup::Skipped | Speedup::Failed(_)
            )
            && (failed.is_some()
                || state.speedup == Speedup::Skipped
                || !app_state::settings(cx).auto_commit_graph);
        let graph_bar = self.render_graph_bar(cx);
        let search_bar = self.render_search_bar(cx);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .key_context("Graph")
            .track_focus(&self.graph_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| window_focus(w, &this.graph_focus, cx)),
            )
            .on_action(cx.listener(Self::on_next))
            .on_action(cx.listener(Self::on_prev))
            .on_action(cx.listener(Self::on_grow_next))
            .on_action(cx.listener(Self::on_grow_prev))
            .on_action(cx.listener(Self::on_clear_picks))
            .child(graph_bar)
            .children(search_bar)
            .when_some(error, |d, e| {
                d.child(crate::ui::pattern::banner(crate::ui::pattern::Tone::Danger, cx).child(e))
            })
            .when_some(quiet, |d, (text, color)| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_1()
                        .text_xs()
                        .text_color(color)
                        .child(crate::ui::icons::inline(crate::ui::icons::QUICK).text_color(color))
                        .child(div().flex_1().min_w_0().child(text)),
                )
            })
            .when(suggest, |d| {
                d.child(
                    crate::ui::pattern::banner(crate::ui::pattern::Tone::Warning, cx)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(s::SLOW_GRAPH)
                                .when_some(failed, |d, e| {
                                    d.child(div().text_xs().text_color(theme.danger).child(e))
                                }),
                        )
                        .when(state.speedup != Speedup::Skipped, |d| {
                            d.child(crate::ui::toolbar::pointer(
                                crate::ui::button::secondary(
                                    "speed-up",
                                    crate::ui::button::Size::Regular,
                                )
                                .label(s::SPEED_UP)
                                .tooltip(s::SPEED_UP_TIP)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(state) = this.repo.as_mut() {
                                        state.speedup = Speedup::Running;
                                    }
                                    this.speed_up_history(cx);
                                })),
                                true,
                            ))
                        }),
                )
            })
            // The header and rows scroll sideways together when the columns need more room than
            // there is; the vertical scrollbar stays at the visible right edge.
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("graph-h")
                            .size_full()
                            .overflow_x_scroll()
                            .track_scroll(&self.graph_h)
                            // The scrollbar's own strip, or it covers the last commit.
                            .when(self.graph_h.max_offset().x > Pixels::ZERO, |d| {
                                d.pb(px(layout::SCROLLBAR_STRIP))
                            })
                            .child(
                                div()
                                    .w(px(table_w))
                                    .h_full()
                                    .flex()
                                    .flex_col()
                                    .child(header)
                                    .child(
                div()
                    .id("graph-scroll")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(|this, e: &MouseDownEvent, _, cx| {
                            if this.autoscroll.is_some() {
                                this.stop_autoscroll(cx);
                            } else {
                                this.start_autoscroll(e.position, cx);
                            }
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        uniform_list(
                            "graph",
                            count,
                            cx.processor(
                                move |this, range: std::ops::Range<usize>, _window, cx| {
                                    let range = range.start + skip..range.end + skip;
                                    let near_end = this
                                        .repo
                                        .as_ref()
                                        .is_some_and(|s| s.wants_page(range.end));
                                    if near_end {
                                        this.load_more(cx);
                                    }
                                    let wanted: Vec<(String, String)> = this
                                        .repo
                                        .as_ref()
                                        .map(|s| {
                                            let end = range.end.min(s.commits.len() + 1);
                                            (range.start.max(1)..end)
                                                .map(|ix| &s.commits[ix - 1])
                                                .map(|c| (c.author_email.clone(), c.id.clone()))
                                                .collect()
                                        })
                                        .unwrap_or_default();
                                    this.request_avatars(wanted, cx);
                                    range
                                        .map(|ix| this.render_graph_row(ix, cx))
                                        .collect::<Vec<_>>()
                                },
                            ),
                        )
                        .track_scroll(&self.graph_scroll)
                        .size_full(),
                    ),
                                    ),
                            ),
                    )
                    // A soft shade on an edge while columns are hidden past it.
                    .map(|d| {
                        let off = -f32::from(self.graph_h.offset().x);
                        let max = f32::from(self.graph_h.max_offset().x);
                        d.children(crate::ui::edges::shades(off > 0.5, off < max - 0.5, &theme))
                    })
                    .horizontal_scrollbar(&self.graph_h)
                    .child(crate::ui::layout::above_strip(
                        self.graph_h.max_offset().x > Pixels::ZERO,
                        &self.graph_scroll,
                    )),
            )
            .when_some(footer, |d, f| {
                d.child(if f == s::NO_COMMITS {
                    crate::ui::pattern::empty(f, cx)
                } else {
                    crate::ui::pattern::loading(f, cx)
                })
            })
    }

    pub(in crate::ui::tab) fn render_graph_row(
        &self,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        if state.is_placeholder(ix) {
            // Counted but not read yet: an empty row of the same height until its page arrives.
            return div()
                .id(("row", ix))
                .h(px(row_height(theme)))
                .into_any_element();
        }
        let selected = match state.selection {
            Selection::WorkingTree => ix == 0,
            Selection::Commit(i) => ix == i + 1,
        };
        let marked = if ix > 0 {
            self.marked.len() > 1 && self.marked.contains(&state.commits[ix - 1].id)
        } else {
            state.compare.is_some() // The selected commit is compared with this row.
        };
        let (hit, current_hit) = if ix > 0 {
            self.search_hit(&state.commits[ix - 1].id)
        } else {
            (false, false)
        };
        // While a search has matches, every other row (the work-in-progress row too) is dimmed.
        let dimmed = !selected && self.search_has_matches() && !hit;
        let bisect_tint = if ix > 0 {
            self.bisect_tint(&state.commits[ix - 1].id, cx)
        } else {
            None
        };
        // The row's lane colour; the work-in-progress row takes the checked-out branch's.
        let lane = graph_view::lane_color(
            &graph_view::lane_palette(theme),
            if ix > 0 {
                state.rows[ix - 1].color
            } else {
                state.head_lane_color().unwrap_or(0)
            },
        );
        let base = div()
            .id(("row", ix))
            // A row's stacked labels close once the pointer is over any other row: their own
            // hover-out is missed when the pointer moves fast (maintainer, 2026-12-18).
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered && this.hovered_refs.is_some_and(|r| r != ix) && !this.refs_held {
                    this.hovered_refs = None;
                    cx.notify();
                }
            }))
            // N2b: a branch label dropped here offers merge, rebase or cherry-pick.
            .when(ix > 0, |d| {
                d.drag_over::<drop::DraggedRef>(|st, _, _, cx| st.bg(cx.theme().drop_target))
                    .on_drop(cx.listener(move |this, d: &drop::DraggedRef, w, cx| {
                        this.on_ref_drop(d, ix, w, cx)
                    }))
            })
            .w_full()
            .h(px(row_height(theme)))
            .flex()
            .items_center()
            .gap_2()
            .pr_3()
            .cursor_pointer()
            // The selected row takes its branch's own colour at full strength, well above the
            // greyed tint of the others (maintainer, 2026-12-18).
            .when(selected, |d| d.child(row_band(lane.opacity(SELECTED_TINT))))
            // Rows picked with Ctrl or Shift are as bright as the selected one (maintainer,
            // 2026-12-21): every picked row is part of the selection.
            .when(!selected && marked, |d| {
                d.child(row_band(lane.opacity(SELECTED_TINT)))
            })
            .when(!selected && self.menu_row == Some(ix), |d| {
                d.bg(theme.list_active.opacity(0.6))
            })
            .when(!selected && !marked && hit, |d| {
                d.bg(theme.warning.opacity(if current_hit { 0.35 } else { 0.14 }))
            })
            // The match mark is drawn over the row's edge so it never shifts the graph sideways.
            .relative()
            .when(hit, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(px(2.))
                        .bg(theme.warning),
                )
            })
            // The selected row also carries a bar on its left edge in the accent colour, so it
            // stands out among tinted branch tips (reported 2026-12-17).
            .when(selected, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(px(crate::ui::layout::SELECTED_BAR))
                        .bg(lane),
                )
            })
            // N2h: the commit being tested and the marked ends while bisecting.
            .when_some(bisect_tint.filter(|_| !selected), |d, c| d.bg(c))
            .when(!selected && !marked && !hit, |d| {
                d.hover(|s| s.bg(theme.list_hover))
            })
            .when(dimmed, |d| d.opacity(SEARCH_DIM))
            .on_click(cx.listener(move |this, ev: &ClickEvent, w, cx| {
                let selection = if ix == 0 {
                    Selection::WorkingTree
                } else {
                    Selection::Commit(ix - 1)
                };
                let m = ev.modifiers();
                // Ctrl+click on the working directory's row compares it with the commit.
                if ix == 0
                    && m.secondary(cx)
                    && let Some(id) = this
                        .repo
                        .as_ref()
                        .and_then(|s| s.selected_commit())
                        .map(|c| c.id.clone())
                {
                    this.compare_with_worktree(id, w, cx);
                    return;
                }
                this.mark(ix, m.secondary(cx), m.shift);
                this.select(selection, cx);
                this.load_picked(cx);
            }));
        if ix == 0 {
            let base = base.when(!selected && !marked && !hit, |d| {
                d.child(row_band(lane_tint(lane)))
            });
            return self.render_wip_row(base, cx);
        }
        let commit = &state.commits[ix - 1];
        let row = state.rows[ix - 1].clone();
        let labels = state
            .refs_by_target
            .get(&commit.id)
            .map(|refs| {
                let mut labels = ref_labels::labels_for(
                    refs,
                    &state.remotes,
                    state.default_remote().as_deref(),
                    state.remote_tags.as_ref(),
                );
                let linked = self.is_linked_worktree();
                let placed: Vec<_> = state
                    .worktrees
                    .iter()
                    .filter(|w| w.head.as_deref() == Some(commit.id.as_str()))
                    .filter_map(|w| {
                        let here = crate::git::worktree::same_path(&w.path, &state.repo.root);
                        // The main checkout open here is the plain local label.
                        (!here || linked).then(|| ref_labels::PlacedWorktree {
                            name: w.name(),
                            path: w.path.display().to_string(),
                            branch: w.branch.as_deref(),
                            changes: state.worktree_changes.get(&w.path).copied().unwrap_or(0),
                            here,
                            main: crate::git::worktree::is_main(&state.worktrees, w),
                        })
                    })
                    .collect();
                ref_labels::place_worktrees(&mut labels, &placed, &commit.id);
                ref_labels::tell_apart(&mut labels);
                labels
            })
            .unwrap_or_default();
        // A detached HEAD (as during a rebase) has no branch label: show where it is.
        let labels = match state.status.as_ref().map(|s| &s.branch) {
            Some(b) if b.head.is_none() && b.oid.as_deref() == Some(commit.id.as_str()) => {
                let mut all = vec![ref_labels::head_label(&commit.id)];
                all.extend(labels);
                all
            }
            _ => labels,
        };
        let now = time::now();
        let face = avatar_face(
            self.avatars.get(&commit.author_email),
            &commit.author_name,
            px(graph_view::FACE),
            theme,
        );
        let state = self.repo.as_ref().expect("repo open");
        let stash = state.stashes.iter().find(|s| s.id == commit.id);
        let menu: MenuBuilder = match stash {
            Some(st) => Box::new(branches::ref_menu(
                cx.entity().downgrade(),
                crate::git::refs::stash_ref(st),
            )),
            None => Box::new(commit_menu(
                cx.entity().downgrade(),
                commit.id.clone(),
                commit.subject.clone(),
                state.status.as_ref().and_then(|s| s.branch.oid.as_deref()) == Some(&commit.id),
                commit.parents.is_empty(),
                if self.marked.contains(&commit.id) {
                    self.marked.len()
                } else {
                    0
                },
                state.github_repo.clone(),
            )),
        };
        let prefs = self.layout_prefs(cx);
        // Every row carries a faint tint of its lane's colour (the maintainer's reference,
        // 2026-12-17), so a branch reads as one band down the graph; the same for tips and
        // other commits, well below the selection's so the selected row stands out.
        let on_head =
            state.status.as_ref().and_then(|s| s.branch.oid.as_deref()) == Some(commit.id.as_str());
        let base = base.when(!selected && !marked && !hit, |d| {
            d.child(row_band(if on_head {
                lane.opacity(HEAD_TINT)
            } else {
                lane_tint(lane)
            }))
        });
        let mut out = base;
        let mut face = Some(face);
        for col in self.graph_cols.clone() {
            out = match col {
                GraphColumn::Refs => {
                    out.child(self.render_refs_cell(ix, &labels, prefs.refs_width, lane, cx))
                }
                GraphColumn::Graph => out.child(
                    div()
                        .relative()
                        .flex_none()
                        .w(px(self.graph_width))
                        .h_full()
                        .overflow_hidden()
                        .child(graph_cell(
                            row.clone(),
                            &graph_view::lane_palette(theme),
                            theme,
                            face.take().unwrap_or_else(|| div().into_any_element()),
                            self.graph_mode,
                            self.graph_width,
                            self.wip_line(ix - 1, theme),
                        ))
                        // Clipped lanes fade into a shade at the column's right edge.
                        .children(crate::ui::edges::shades(
                            false,
                            self.graph_mode == layout::GraphMode::Clipped,
                            theme,
                        )),
                ),
                // A thin rule in the commit's lane colour at the message's left edge.
                GraphColumn::Message => out.child(
                    div()
                        .flex()
                        .items_center()
                        .flex_1()
                        .min_w(px(layout::MESSAGE_MIN / 2.))
                        .border_l_2()
                        .border_color(lane)
                        .pl_2()
                        .children(self.row_marks(ix, &commit.id, &labels, cx))
                        .child(clip(("subject", ix), commit.subject.clone()).flex_1()),
                ),
                GraphColumn::Author => out.child(
                    clip(("author", ix), commit.author_name.clone())
                        .flex_none()
                        .w(px(prefs.author_width))
                        .text_color(theme.muted_foreground),
                ),
                GraphColumn::Date => out.child(
                    crate::ui::labels::clip_with_tip(
                        ("date", ix),
                        crate::ui::strings::ago(commit.author_time, now),
                        time::exact(commit.author_time),
                    )
                    .flex_none()
                    .w(px(prefs.date_width))
                    .text_color(theme.muted_foreground),
                ),
                GraphColumn::Sha => out.child(
                    div()
                        .flex_none()
                        .overflow_hidden()
                        .w(px(prefs.sha_width))
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(commit.id[..8].to_string()),
                ),
            };
        }
        // The row stays marked while its right-click menu is open (cleared when the menu goes).
        let weak = cx.entity().downgrade();
        out.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _, _, cx| {
                this.menu_row = Some(ix);
                cx.notify();
            }),
        )
        .context_menu(crate::ui::menus::full(move |m, window, mcx| {
            let weak = weak.clone();
            mcx.subscribe_self(move |_, _: &DismissEvent, cx| {
                let _ = weak.update(cx, |t, cx| {
                    if t.menu_row == Some(ix) {
                        t.menu_row = None;
                        cx.notify();
                    }
                });
            })
            .detach();
            menu(m, window, mcx)
        }))
        .into_any_element()
    }

    /// The work-in-progress row laid out in the graph's columns: nothing under the labels, a
    /// dashed ring in the checked-out branch's lane, and what is in flight under the message.
    pub(in crate::ui::tab) fn render_wip_row(
        &self,
        base: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let prefs = self.layout_prefs(cx);
        let (column, color) = state
            .wip_lane()
            .map_or((0, theme.muted_foreground), |(i, lane)| {
                let row = &state.rows[i];
                (
                    lane,
                    graph_view::lane_color(&graph_view::lane_palette(theme), row.color),
                )
            });
        let content = self.wip_row_content(cx);
        let mut content = Some(content);
        let mut out = base;
        for (i, &col) in self.graph_cols.iter().enumerate() {
            let ahead = &self.graph_cols[i..];
            let width = match col {
                GraphColumn::Refs => prefs.refs_width,
                GraphColumn::Author => prefs.author_width,
                GraphColumn::Date => prefs.date_width,
                GraphColumn::Sha => prefs.sha_width,
                GraphColumn::Graph | GraphColumn::Message => 0.,
            };
            out = match col {
                GraphColumn::Graph => out.child(
                    div()
                        .flex_none()
                        .w(px(self.graph_width))
                        .h_full()
                        .overflow_hidden()
                        .child(graph_view::wip_cell(
                            column,
                            color,
                            theme,
                            self.graph_mode,
                            self.graph_width,
                        )),
                ),
                GraphColumn::Message => out.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_1()
                        .min_w(px(layout::MESSAGE_MIN / 2.))
                        .pl_2()
                        .children(content.take().unwrap_or_default()),
                ),
                // Empty cells after the message give their room to it, unless the lanes come later
                // and must stay in their column.
                _ if content.is_none() && !ahead.contains(&GraphColumn::Graph) => out,
                _ => out.child(div().flex_none().w(px(width))),
            };
        }
        out.into_any_element()
    }

    /// The refs column: the most relevant label and "+N", tinted with the commit's lane colour.
    /// Hovering opens one panel just below the cell listing the other refs (the full first one
    /// when it is the only label), drawn above the rows under it; the row itself does not move.
    /// Click selects, double-click checks out, right-click opens the ref's menu.
    pub(in crate::ui::tab) fn render_refs_cell(
        &self,
        ix: usize,
        labels: &[Label],
        width: f32,
        lane: Hsla,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let expanded = self.hovered_refs == Some(ix) && !labels.is_empty();
        let pics = self.remote_pics();
        let mut cell = div()
            .id(("refs", ix))
            .debug_selector(move || format!("refs-cell-{ix}"))
            .relative()
            .flex_none()
            .w(px(width))
            .h_full()
            .flex()
            .items_center()
            .gap_1()
            .pl_1()
            .overflow_hidden();
        let badge = self.pr_badge(ix, labels, cx);
        if let Some(first) = labels.first() {
            // What "+N" and a pull request badge leave to the first label. Only whether
            // it is drawn tight comes from this guess; the flex row gives the chip the room there
            // really is.
            let em = crate::ui::zoom::unzoom(theme.font_size) * 0.75;
            let mut room = width - 4.;
            if labels.len() > 1 {
                room -= text_width((labels.len() - 1).to_string().len() + 1, em) + 4.;
            }
            if let Some(pr) = self.pr_of_labels(labels) {
                // "#12 ✓" in its padding and border, and the gap before it.
                room -= text_width(pr.number.to_string().len() + 2, em) + 18.;
            }
            cell = cell
                .child(
                    label_chip_plain(
                        ("ref-first", ix),
                        first,
                        &theme,
                        &pics,
                        ChipRoom::in_column(first, room, width, em),
                        Some(lane),
                        self.is_switching(first),
                    )
                    .flex_shrink(1.)
                    .h(px(chip_height(&theme))),
                )
                .when(labels.len() > 1, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!("+{}", labels.len() - 1)),
                    )
                })
                // Only entering expands; leaving is seen by the expansion, which covers the cell.
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered && this.hovered_refs != Some(ix) {
                        this.hovered_refs = Some(ix);
                        cx.notify();
                    }
                }));
        }
        // N2b: the row's first local branch can be dragged onto another row.
        let cell = match Self::draggable_ref(labels) {
            Some(r) => cell.on_drag(r, |d, _, _, cx| cx.new(|_| d.clone())),
            None => cell,
        };
        let cell = cell.children(badge);
        if !expanded {
            return cell.into_any_element();
        }
        let weak = cx.entity().downgrade();
        // Maintainer, 2026-12-15 and 2026-12-18: every label stacks down from the cell itself,
        // one row's height each, flush, no border or shadow, each in its lane colour, drawn
        // above the rows under it. The first sits where the cell is, so the pointer stays inside.
        // Every label, the first included: the cell clips its name, the panel shows it whole.
        let listed: Vec<&Label> = labels.iter().collect();
        // Full names in the panel: it floats over the next columns, so it is not held to the cell.
        let chip_max = ChipRoom::wide(px(480.));
        let items = listed.into_iter().enumerate().map(|(i, l)| {
            let r = l.r#ref.clone();
            let acts = l.acts();
            // Another worktree's label (or a branch checked out there): a double-click opens
            // that worktree here, its work in progress included (maintainer, 2026-12-18).
            let other = l.elsewhere.clone().map(std::path::PathBuf::from);
            let item = div()
                .id(SharedString::from(format!("ref-item-{ix}-{i}")))
                .pl_1()
                .cursor_pointer()
                // Flush, one under the next, with no gap (maintainer, 2026-12-18).
                // A solid backing under the chip's wash, so the rows beneath do not show through.
                .child(
                    div().radius_row().bg(theme.background).child(
                        label_chip_plain(
                            SharedString::from(format!("ref-chip-{ix}-{i}")),
                            l,
                            &theme,
                            &pics,
                            chip_max,
                            Some(lane),
                            self.is_switching(l),
                        )
                        // `hover` needs an id: without one GPUI repaints for no hover change, and the
                        // label first under the pointer stayed lit (maintainer, 2026-12-30).
                        .id(SharedString::from(format!("ref-stack-{ix}-{i}")))
                        .h(px(chip_height(&theme)))
                        // As wide as the cell at least, so the stack lines up as one column.
                        .min_w(px(width - 8.))
                        // The outline tells the label under the pointer from the checked-out one,
                        // which is always filled.
                        .hover(|d| {
                            d.bg(lane.opacity(0.90))
                                .border_color(theme.foreground)
                                .text_color(crate::ui::labels::on_color(lane))
                        }),
                    ),
                )
                .on_click(cx.listener({
                    let r = r.clone();
                    move |this, e: &ClickEvent, w, cx| {
                        cx.stop_propagation();
                        if e.click_count() == 2
                            && let Some(path) = other.clone()
                        {
                            this.open_worktree(path, super::tools::Target::Here, w, cx);
                        } else if e.click_count() == 2 && acts {
                            this.activate_ref(r.clone(), w, cx);
                        } else {
                            this.select(Selection::Commit(ix - 1), cx);
                        }
                    }
                }));
            if acts {
                item.context_menu(crate::ui::menus::full(branches::ref_menu(weak.clone(), r)))
                    .into_any_element()
            } else {
                item.into_any_element()
            }
        });
        // The first label a checkout or menu can act on (a detached HEAD's label cannot).
        if !labels.iter().any(|l| l.acts()) {
            return cell.into_any_element();
        }
        let panel = div()
            .id(("refs-panel", ix))
            // The first label lands exactly on the cell's own chip, centred in the row; the
            // rest follow it with no gap (maintainer, 2026-12-22).
            .pt(px((row_height(&theme) - chip_height(&theme)) / 2.))
            .flex()
            .flex_col()
            .children(items);
        let expansion = div()
            .id(("refs-pop", ix))
            // Blocks the rows beneath: moving down the stack hovered the next row's labels,
            // which took the stack over (maintainer, 2026-12-18).
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .flex()
            .flex_col()
            .on_hover(cx.listener(|this, hovered: &bool, window, cx| {
                if *hovered {
                    this.refs_held = false;
                } else if crate::ui::menus::any_open(window, cx) {
                    // The menu opened over the labels covers the pointer: collapsing now would
                    // drop the element that owns the menu, and the menu with it.
                    this.refs_held = true;
                } else {
                    this.hovered_refs = None;
                    cx.notify();
                }
            }))
            .child(panel);
        cell.child(deferred(expansion).with_priority(1))
            .into_any_element()
    }
}
