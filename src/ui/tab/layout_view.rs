//! The repository view's frame: the welcome page, splitters, column fitting and view toggles.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    /// The toolbar's one Open button (S4c): a click picks a folder to open; its caret (or a
    /// right-click) offers Open and Clone. Repository settings live in Settings' Repository group
    /// and Refresh on F5, so neither has a toolbar button of its own.
    pub(in crate::ui::tab) fn render_open_button(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let weak = cx.entity().downgrade();
        self.tool("open", crate::ui::icons::OPEN_REPO, s::TB_OPEN)
            .tooltip(s::OPEN_REPO)
            .menu_tip(s::TB_OPEN_MENU)
            .on_click(cx.listener(|this, _, w, cx| this.on_open(&OpenRepo, w, cx)))
            .menu(move |menu, _, _| {
                let (w1, w2, w3) = (weak.clone(), weak.clone(), weak.clone());
                menu.item(
                    PopupMenuItem::new(s::OPEN_REPO)
                        .icon(crate::ui::icons::OPEN_REPO)
                        .on_click(move |_, w, cx| {
                            let _ = w1.update(cx, |t, cx| t.on_open(&OpenRepo, w, cx));
                        }),
                )
                .item(
                    PopupMenuItem::new(s::CLONE_MENU)
                        .icon(crate::ui::icons::CLONE)
                        .on_click(move |_, w, cx| {
                            let _ = w2.update(cx, |t, cx| t.clone_dialog(w, cx));
                        }),
                )
                .item(
                    PopupMenuItem::new(s::NEW_REPO_MENU)
                        .icon(crate::ui::icons::NEW_REPO)
                        .on_click(move |_, w, cx| {
                            let _ = w3.update(cx, |t, cx| t.new_repo_dialog(w, cx));
                        }),
                )
            })
    }

    /// The empty window (no repository open): Open, Clone, the recent repositories and those in
    /// the repositories folder, nothing else (phase 18c). git's version shows only when git is missing or too old.
    pub(in crate::ui::tab) fn render_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        // Centred by its margins, not by `justify_center`, which pushes the top of a list taller
        // than the window out of reach.
        let page = div()
            .my_auto()
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .child(img(app_icon()).size(px(72.)).flex_none())
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(s::APP_NAME),
            )
            .when_some(self.git_version.as_ref().err(), |d, e| {
                d.child(
                    div()
                        .max_w(rems(30.))
                        .text_color(theme.danger)
                        .child(e.clone()),
                )
            })
            .when_some(self.open_error.clone(), |d, e| {
                d.child(div().max_w(rems(30.)).text_color(theme.danger).child(e))
            })
            .when_some(self.missing_recent.clone(), |d, path| {
                d.child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("forget-missing", crate::ui::button::Size::Small)
                        .label(s::RECENT_FORGET)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            app_state::update_settings(cx, |s| s.forget_recent(&path));
                            this.missing_recent = None;
                            this.unopened = None;
                            cx.emit(TabEvent::Changed);
                            this.open_error = None;
                            cx.notify();
                        })),
                    true,
                ))
            })
            .child(self.open_buttons("empty", cx))
            .child(
                div()
                    .w(rems(24.))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(self.recent_list("empty-recent", usize::MAX, cx))
                    .child(self.folder_list(cx)),
            );
        div()
            .id("empty-window")
            .size_full()
            .flex()
            .flex_col()
            .p_4()
            .overflow_y_scrollbar()
            .child(page)
            .into_any_element()
    }

    /// Double-clicking a column's splitter fits the column to its widest cell among the loaded
    /// commits (the graph column to all its lanes).
    pub(in crate::ui::tab) fn auto_fit(
        &mut self,
        c: GraphColumn,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let theme = cx.theme().clone();
        let now = time::now();
        let commits = state.commits.iter().take(2000);
        let (texts, mono, extra): (Vec<String>, bool, f32) = match c {
            GraphColumn::Graph | GraphColumn::Message => (Vec::new(), false, 0.),
            GraphColumn::Author => (
                commits.map(|m| m.author_name.to_string()).collect(),
                false,
                0.,
            ),
            GraphColumn::Date => (
                commits
                    .map(|m| crate::ui::strings::ago(m.author_time, now))
                    .collect(),
                false,
                0.,
            ),
            GraphColumn::Sha => (
                commits.map(|m| m.id.chars().take(8).collect()).collect(),
                true,
                0.,
            ),
            // A ref pill: its name plus its icons and padding.
            GraphColumn::Refs => (
                state
                    .refs_by_target
                    .values()
                    .flatten()
                    .map(|r| r.name.to_string())
                    .collect(),
                false,
                56.,
            ),
        };
        let mut style = window.text_style();
        if mono {
            style.font_family = theme.mono_font_family.clone();
        }
        let size = if mono {
            theme.font_size * 0.75
        } else {
            theme.font_size
        };
        let font = style.font();
        let widest = texts
            .into_iter()
            .map(|t| {
                let run = TextRun {
                    len: t.len(),
                    font: font.clone(),
                    color: theme.foreground,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                crate::ui::zoom::unzoom(
                    window
                        .text_system()
                        .shape_line(t.into(), size, &[run], None)
                        .width,
                )
            })
            .fold(0f32, f32::max);
        let mut prefs = self.layout_prefs(cx);
        let width = if c == GraphColumn::Graph {
            layout::graph_fit(self.graph_lanes_width)
        } else {
            layout::fit_width(widest + extra)
        };
        layout::Splitter {
            edge: layout::Edge::Column(c),
            start_x: 0.,
            start_width: width,
            lanes_width: self.graph_lanes_width,
        }
        .apply(width, &mut prefs);
        self.save_layout(prefs, cx);
        cx.notify();
    }

    /// The strip between two panels (or two column headers) that the mouse drags to resize.
    pub(in crate::ui::tab) fn splitter(
        &self,
        id: impl Into<ElementId>,
        edge: layout::Edge,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let dragging = self.splitter.is_some_and(|s| s.edge == edge);
        div()
            .id(id)
            .debug_selector(move || format!("splitter-{edge:?}"))
            .flex_none()
            .w(px(layout::SPLITTER))
            .h_full()
            .cursor_col_resize()
            .flex()
            .justify_center()
            // A visible 1 px rule in the middle of the wider grab area.
            .child(div().w(px(1.)).h_full().bg(theme.border))
            .when(dragging, |d| d.bg(theme.drag_border))
            .hover(|d| d.bg(theme.drag_border.opacity(0.6)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    // A double-click on a column's splitter fits the column to its content.
                    if let (2, layout::Edge::Column(c)) = (e.click_count, edge) {
                        this.auto_fit(c, window, cx);
                        return;
                    }
                    this.splitter = Some(layout::Splitter {
                        edge,
                        start_x: crate::ui::zoom::unzoom(e.position.x),
                        start_width: width,
                        lanes_width: this.graph_lanes_width,
                    });
                    // No stop_propagation: GPUI's own drag listener on this element must also
                    // see the press, or the drag never starts.
                }),
            )
            .on_drag(SplitDrag, |d, _, _, cx| cx.new(|_| d.clone()))
    }

    pub(in crate::ui::tab) fn render_repo(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let width = crate::ui::zoom::unzoom(window.viewport_size().width);
        let mut panels = layout::panels(width, &self.layout_prefs(cx));
        if self.sidebar_peek && panels.folded {
            panels.folded = false;
            panels.sidebar = self
                .layout_prefs(cx)
                .sidebar_width
                .clamp(layout::SIDEBAR_MIN, layout::SIDEBAR_MAX);
        }
        self.panels = panels;
        let (sidebar_w, detail_w) = (panels.sidebar, panels.detail);
        div()
            .size_full()
            .flex()
            .flex_col()
            .on_drag_move::<SplitDrag>(cx.listener(|this, e, _, cx| this.on_split_move(e, cx)))
            .on_drop::<SplitDrag>(cx.listener(|this, _, _, cx| this.end_split(cx)))
            .child(self.render_banners(cx))
            .children(self.render_view_banner(cx))
            .child(self.render_history_banners(cx))
            .children(self.render_bisect_banner(cx))
            .children(self.render_lfs_banner(cx))
            .children(self.render_tidy_banner(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .flex_none()
                            .h_full()
                            .flex()
                            .opacity(self.solidity(s::Dims::All))
                            .child(self.render_sidebar(cx)),
                    )
                    .when(!panels.folded, |d| {
                        d.child(self.splitter(
                            "split-sidebar",
                            layout::Edge::Sidebar,
                            sidebar_w,
                            cx,
                        ))
                    })
                    .child(if self.editor.is_some() {
                        self.render_editor(cx)
                    } else if self.split.is_some() {
                        self.render_split(cx)
                    } else if self.rebase.is_some() {
                        self.render_rebase(cx)
                    } else if self.conflict.is_some() {
                        // The graph stays in view above the file being resolved (plan
                        // `switching-and-conflicts`): the conflict opens like a diff, from the
                        // right panel's list, and closes back to the full graph.
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .id("conflict-graph")
                                    .h(relative(layout::CONFLICT_GRAPH_SHARE))
                                    .flex_none()
                                    .min_h_0()
                                    .overflow_hidden()
                                    .flex()
                                    .border_b_1()
                                    .border_color(cx.theme().border)
                                    .child(self.render_graph(window, cx)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .flex()
                                    .child(self.render_conflict(cx)),
                            )
                            .into_any_element()
                    } else if self.explore.is_some() {
                        self.render_explore(window, cx)
                    } else if self.diff_open.is_some() {
                        self.render_diff(window, cx).into_any_element()
                    } else if self.log_view.is_some() {
                        self.render_log_view(window, cx)
                    } else if self.pr_view.is_some() {
                        self.render_pr(cx)
                    } else if self.issue_view.is_some() {
                        self.render_issue(cx)
                    } else if self
                        .repo
                        .as_ref()
                        .is_some_and(|s| s.status.is_none() && s.commits.is_empty())
                    {
                        // Only before anything is read: a worktree switch keeps the graph on
                        // screen while the new folder's status is read.
                        crate::ui::pattern::waiting(s::OPENING_REPO, cx).into_any_element()
                    } else {
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .opacity(self.solidity(s::Dims::All))
                            .child(self.render_graph(window, cx))
                            .into_any_element()
                    })
                    .child(self.splitter("split-detail", layout::Edge::Detail, detail_w, cx))
                    .child(
                        div()
                            .flex_none()
                            .h_full()
                            .flex()
                            .opacity(self.solidity(s::Dims::Changes))
                            .child(self.render_detail(cx)),
                    ),
            )
    }

    /// Turns every file list round: A to Z, or Z to A. Remembered.
    pub(in crate::ui::tab) fn toggle_file_sort(&mut self, cx: &mut Context<Self>) {
        let to = !self.settings.files_descending;
        self.settings.files_descending = to;
        app_state::update_settings(cx, |s| s.files_descending = to);
        cx.notify();
    }

    pub(in crate::ui::tab) fn view_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.entity().downgrade();
        let theme = cx.theme().clone();
        let descending = self.settings.files_descending;
        let (icon, tip) = match descending {
            false => (icons::SORT_A_Z, s::SORT_A_Z),
            true => (icons::SORT_Z_A, s::SORT_Z_A),
        };
        let sort = crate::ui::toolbar::pointer(
            crate::ui::button::icon("file-sort", icon, tip, false)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_file_sort(cx))),
            true,
        );
        let views = crate::ui::button::icon_segmented(
            "file-view",
            vec![
                crate::ui::button::IconSegment {
                    icon: icons::FILES_AS_PATHS,
                    tip: s::PATH_VIEW.into(),
                    chosen: !self.tree_view,
                },
                crate::ui::button::IconSegment {
                    icon: icons::FILES_AS_TREE,
                    tip: s::TREE_VIEW.into(),
                    chosen: self.tree_view,
                },
            ],
            move |i, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.tree_view = i == 1;
                    cx.notify();
                });
            },
            theme.border,
        );
        div().flex().items_center().gap_1().child(sort).child(views)
    }
}
