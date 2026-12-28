//! Exploring history: commit search in the graph (Ctrl+F), graph filters (show only or hide
//! branches, author, dates), file history, blame, comparing two revisions, taking a file from
//! another revision, and the links in commit messages.

use std::collections::HashSet;
use std::rc::Rc;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};

use super::*;
use crate::app::links::{self, Link};
use crate::git::blame::Blame;
use crate::git::file_history::FileCommit;
use crate::git::history::github_file_url;
use crate::git::log::{self, Walk};
use crate::git::runner::Progress;
use crate::git::search::{Field, Query};
use crate::ui::labels::clip_with_tip;
mod search;
mod views;

type Menu = PopupMenu;
/// A menu item's action on the workspace.
type Act = Rc<dyn Fn(&mut Tab, &mut Window, &mut Context<Tab>)>;

/// The search bar over the graph, per window.
pub(super) struct SearchBar {
    pub input: Entity<InputState>,
    pub field: Field,
    pub match_case: bool,
    pub regex: bool,
    pub whole_word: bool,
    /// The query the results belong to.
    pub ran: Option<Query>,
    pub results: Vec<String>,
    pub set: HashSet<String>,
    /// More results may follow the ones read.
    pub more: bool,
    /// The search running now (cancelled by a newer one).
    pub running: Option<Progress>,
    pub error: Option<String>,
    /// The match shown now (index into `results`).
    pub current: Option<usize>,
    /// Step to the next match once the next page arrives.
    advance: bool,
    /// The search that starts once typing pauses (replaced by each keystroke).
    typing: Option<Task<()>>,
    _sub: Subscription,
}

/// How long typing pauses before the search runs on its own: the graph highlights as you type
/// without a git walk per keystroke.
const SEARCH_AS_YOU_TYPE: std::time::Duration = std::time::Duration::from_millis(300);

/// What the centre shows in place of the graph while exploring a file or a comparison.
pub(super) enum Explore {
    History {
        path: String,
        items: Option<Result<Vec<FileCommit>, String>>,
        selected: Option<usize>,
    },
    Blame {
        rev: Option<String>,
        path: String,
        ignore_ws: bool,
        blame: Option<Result<Blame, String>>,
        /// Syntax colours for each line, once worked out (decisions/syntax-colours.md).
        colours: Option<std::sync::Arc<Vec<crate::app::syntax::LineSpans>>>,
    },
    /// Every file in a commit's tree; a click shows the file as it is there.
    Browse {
        rev: String,
        files: Option<Result<Vec<String>, String>>,
    },
}

impl Tab {
    /// The file a file history or blame is about, for Edit and Open in external editor.
    pub(super) fn explore_path(&self) -> Option<String> {
        match self.explore.as_ref()? {
            Explore::History { path, .. } | Explore::Blame { path, .. } => Some(path.clone()),
            _ => None,
        }
    }
}

pub(super) fn field_label(f: Field) -> &'static str {
    match f {
        Field::Message => s::SEARCH_MESSAGE.get(),
        Field::Author => s::SEARCH_AUTHOR.get(),
        Field::Id => s::SEARCH_ID.get(),
        Field::Changes => s::SEARCH_CHANGES.get(),
        Field::ChangedLines => s::SEARCH_CHANGED_LINES.get(),
        Field::Path => s::SEARCH_PATH.get(),
    }
}

/// The full ref name a ref label stands for, for the graph walk.
fn full_ref(r: &crate::git::refs::Ref) -> Option<String> {
    match r.kind {
        RefKind::Branch => Some(format!("refs/heads/{}", r.name)),
        RefKind::Remote => Some(format!("refs/remotes/{}", r.name)),
        RefKind::Tag => Some(format!("refs/tags/{}", r.name)),
        RefKind::Stash => None,
    }
}

fn short(id: &str) -> String {
    id.chars().take(8).collect()
}

impl Tab {
    // Search

    pub(super) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bar) = self.search.take()
            && let Some(p) = bar.running
        {
            p.cancel();
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn query(&self, cx: &App) -> Option<Query> {
        let bar = self.search.as_ref()?;
        let q = Query {
            text: bar.input.read(cx).value().trim().to_string(),
            field: bar.field,
            match_case: bar.match_case,
            regex: bar.regex,
            whole_word: bar.whole_word,
        };
        (!q.is_empty()).then_some(q)
    }

    /// Enter in the box: the next match of the same search, or a new search.
    pub(super) fn start_search(&mut self, cx: &mut Context<Self>) {
        let q = self.query(cx);
        let Some(bar) = self.search.as_mut() else {
            return;
        };
        if q.is_some() && bar.ran == q && bar.running.is_none() {
            self.search_step(1, cx);
            return;
        }
        self.run_search(q, cx);
    }

    /// Typing in the box: once it pauses, search for the new text (never steps to the next match).
    fn search_after_pause(&mut self, cx: &mut Context<Self>) {
        let Some(bar) = self.search.as_mut() else {
            return;
        };
        bar.typing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_AS_YOU_TYPE).await;
            let _ = this.update(cx, |this, cx| {
                let q = this.query(cx);
                if this.search.as_ref().is_some_and(|b| b.ran != q) {
                    this.run_search(q, cx);
                }
            });
        }));
    }

    /// A search ran and found something: rows that do not match are dimmed.
    pub(super) fn search_has_matches(&self) -> bool {
        self.search
            .as_ref()
            .is_some_and(|b| b.ran.is_some() && !b.results.is_empty())
    }

    // Jumping to a commit

    /// After a page arrives: carries on with a jump waiting for its commit.
    pub(super) fn continue_jump(&mut self, cx: &mut Context<Self>) {
        if let Some((id, say)) = self.pending_jump.take() {
            self.jump_to_commit(id, say, cx);
            if self.pending_jump.is_none() {
                self.finish_pair(cx);
            }
        }
    }

    // Graph filters

    pub(super) fn set_walk(&mut self, walk: Walk, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        if state.walk == walk {
            return;
        }
        state.walk = walk;
        state.selection = Selection::WorkingTree;
        let busy = state.refreshing;
        self.marked.clear();
        if busy {
            // The running refresh read the old walk: read again when it ends.
            self.refresh_pending = true;
        } else {
            self.refresh(cx);
        }
        // Matches follow what the graph shows.
        if let Some(bar) = self.search.as_mut() {
            bar.ran = None;
        }
        self.start_search(cx);
        cx.notify();
    }

    pub(super) fn toggle_first_parent(&mut self, cx: &mut Context<Self>) {
        let mut w = self.walk();
        w.first_parent = !w.first_parent;
        self.set_walk(w, cx);
    }

    pub(super) fn toggle_merges_only(&mut self, cx: &mut Context<Self>) {
        let mut w = self.walk();
        w.merges_only = !w.merges_only;
        self.set_walk(w, cx);
    }

    fn walk(&self) -> Walk {
        self.repo
            .as_ref()
            .map(|s| s.walk.clone())
            .unwrap_or_default()
    }

    pub(super) fn solo_ref(&mut self, full: String, add: bool, cx: &mut Context<Self>) {
        let mut w = self.walk();
        if !add {
            w.only.clear();
        }
        if !w.only.contains(&full) {
            w.only.push(full.clone());
        }
        w.hide.retain(|h| *h != full);
        self.set_walk(w, cx);
    }

    pub(super) fn hide_ref(&mut self, full: String, cx: &mut Context<Self>) {
        let mut w = self.walk();
        w.only.retain(|o| *o != full);
        if !w.hide.contains(&full) {
            w.hide.push(full);
        }
        self.set_walk(w, cx);
    }

    // Saved views (N2f)

    /// The saved views of this repository.
    pub(super) fn saved_views(&self) -> Vec<crate::app::views::SavedView> {
        self.repo
            .as_ref()
            .map(|s| self.settings.repo(&s.repo.root).views)
            .unwrap_or_default()
    }

    /// Shows the graph through saved view `name`.
    pub(super) fn apply_view(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(v) = self.saved_views().into_iter().find(|v| v.name == name) else {
            return;
        };
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let refs: Vec<String> = state
            .refs
            .iter()
            .filter_map(|r| match r.kind {
                RefKind::Tag => Some(format!("refs/tags/{}", r.name)),
                _ => crate::app::repo_view::full_branch_ref(r),
            })
            .collect();
        let w = v.to_walk(
            &refs,
            crate::app::views::today(),
            self.settings.show_private_refs,
        );
        if let Some(c) = &v.columns {
            let prefs = c.apply(self.layout_prefs(cx));
            self.save_layout(prefs, cx);
        }
        // The search reopens on the next frame, where a window is at hand for its box.
        self.view_search = Some(v.search.clone());
        self.set_walk(w, cx);
        cx.notify();
    }

    /// Opens (or closes) the graph search as a saved view left it.
    pub(super) fn restore_view_search(
        &mut self,
        q: Option<crate::git::search::Query>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(q) = q else {
            self.close_search(window, cx);
            return;
        };
        self.open_search(window, cx);
        if let Some(bar) = self.search.as_mut() {
            bar.field = q.field;
            bar.match_case = q.match_case;
            bar.regex = q.regex;
            bar.whole_word = q.whole_word;
            let input = bar.input.clone();
            input.update(cx, |i, cx| i.set_value(q.text.clone(), window, cx));
        }
        self.start_search(cx);
    }

    /// Saves the filters in force as a named view (asking for its name).
    pub(super) fn save_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt_checked(
            window,
            cx,
            (s::VIEW_SAVE_TITLE.get(), s::SAVE.get()),
            vec![(s::VIEW_NAME_FIELD.get(), String::new())],
            |v| (!crate::app::views::valid_name(&v[0])).then_some(s::VIEW_NAME_NEEDED.get()),
            |this, v, _, cx| {
                let name = v[0].trim().to_string();
                if !crate::app::views::valid_name(&name) {
                    return;
                }
                let Some(root) = this.repo.as_ref().map(|s| s.repo.root.clone()) else {
                    return;
                };
                let mut view = crate::app::views::SavedView::from_walk(&name, &this.walk());
                view.search = this.query(cx);
                view.columns = Some(crate::app::views::ViewColumns::from_layout(
                    &this.layout_prefs(cx),
                ));
                crate::ui::app_state::update_settings(cx, |set| {
                    set.update_repo(&root, |p| {
                        p.views.retain(|o| o.name != view.name);
                        p.views.push(view);
                    })
                });
                this.op_notice = Some(s::view_saved(&name));
                cx.notify();
            },
        );
    }

    pub(super) fn delete_view(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(root) = self.repo.as_ref().map(|s| s.repo.root.clone()) else {
            return;
        };
        crate::ui::app_state::update_settings(cx, |set| {
            set.update_repo(&root, |p| p.views.retain(|o| o.name != name))
        });
        cx.notify();
    }

    fn filter_author(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.walk().author.unwrap_or_default();
        self.prompt(
            window,
            cx,
            s::FILTER_AUTHOR_TITLE.get(),
            vec![(s::FILTER_AUTHOR_FIELD.get(), current)],
            s::APPLY.get(),
            |this, v, _, cx| {
                let mut w = this.walk();
                w.author = (!v[0].is_empty()).then(|| v[0].clone());
                this.set_walk(w, cx);
            },
        );
    }

    fn filter_dates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let w = self.walk();
        self.prompt(
            window,
            cx,
            s::FILTER_DATES_TITLE.get(),
            vec![
                (s::FILTER_FROM.get(), w.since.unwrap_or_default()),
                (s::FILTER_TO.get(), w.until.unwrap_or_default()),
            ],
            s::APPLY.get(),
            |this, v, _, cx| {
                if v.iter().any(|d| !d.is_empty() && !log::is_day(d)) {
                    this.op_error = Some(s::BAD_DAY.to_string());
                    cx.notify();
                    return;
                }
                let mut w = this.walk();
                w.since = (!v[0].is_empty()).then(|| v[0].clone());
                w.until = (!v[1].is_empty()).then(|| v[1].clone());
                this.set_walk(w, cx);
            },
        );
    }

    /// The row over the graph: Search, Filter, and a chip for each filter in force.
    pub(super) fn render_graph_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let walk = self.walk();
        let weak = cx.entity().downgrade();
        let name = |full: &str| {
            full.strip_prefix("refs/heads/")
                .or_else(|| full.strip_prefix("refs/remotes/"))
                .or_else(|| full.strip_prefix("refs/tags/"))
                .unwrap_or(full)
                .to_string()
        };
        let mut chips: Vec<(String, Walk)> = Vec::new();
        if !walk.only.is_empty() {
            let mut w = walk.clone();
            w.only.clear();
            let names: Vec<String> = walk.only.iter().map(|f| name(f)).collect();
            chips.push((crate::msg!("filter-only-list", list = names.join(", ")), w));
        }
        if !walk.hide.is_empty() {
            let mut w = walk.clone();
            w.hide.clear();
            let names: Vec<String> = walk.hide.iter().map(|f| name(f)).collect();
            chips.push((
                crate::msg!("filter-hidden-list", list = names.join(", ")),
                w,
            ));
        }
        if let Some(a) = &walk.author {
            let mut w = walk.clone();
            w.author = None;
            chips.push((crate::msg!("filter-by-a", a), w));
        }
        if walk.since.is_some() || walk.until.is_some() {
            let mut w = walk.clone();
            w.since = None;
            w.until = None;
            let text = [
                walk.since
                    .as_ref()
                    .map(|d| crate::msg!("filter-from-short-d", d)),
                walk.until
                    .as_ref()
                    .map(|d| crate::msg!("filter-to-short-d", d)),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
            chips.push((text, w));
        }
        if walk.first_parent {
            let mut w = walk.clone();
            w.first_parent = false;
            chips.push((s::WALK_FIRST_PARENT.to_string(), w));
        }
        if walk.merges_only {
            let mut w = walk.clone();
            w.merges_only = false;
            chips.push((s::WALK_MERGES_ONLY.to_string(), w));
        }
        let (first_parent, merges_only) = (walk.first_parent, walk.merges_only);
        let filtered = !walk.is_default();
        let flat = !walk.keeps_lines();
        let (wa, wb, wc) = (weak.clone(), weak.clone(), weak.clone());
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .px_2()
            // A fixed height, so the progress and its Cancel button never move the graph.
            .h(rems(crate::ui::layout::GRAPH_BAR_H))
            .overflow_hidden()
            .border_b_1()
            .border_color(theme.border)
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::icon(
                    "graph-search",
                    crate::ui::icons::FIND,
                    s::SEARCH,
                    self.search.is_some(),
                )
                .on_click(cx.listener(|this, _, w, cx| this.open_search(w, cx))),
                true,
            ))
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::icon(
                    "graph-filter",
                    crate::ui::icons::FILTER,
                    s::FILTER,
                    filtered,
                )
                .dropdown_menu(crate::ui::menus::full(move |menu: Menu, _, _| {
                    let (a, b, c) = (wa.clone(), wb.clone(), wc.clone());
                    let (d, e) = (wa.clone(), wa.clone());
                    menu.item(
                        PopupMenuItem::new(s::FILTER_AUTHOR).on_click(move |_, w, cx| {
                            let _ = a.update(cx, |t, cx| t.filter_author(w, cx));
                        }),
                    )
                    .item(
                        PopupMenuItem::new(s::FILTER_DATES).on_click(move |_, w, cx| {
                            let _ = b.update(cx, |t, cx| t.filter_dates(w, cx));
                        }),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::new(s::WALK_FIRST_PARENT)
                            .checked(first_parent)
                            .on_click(move |_, _, cx| {
                                let _ = d.update(cx, |t, cx| t.toggle_first_parent(cx));
                            }),
                    )
                    .item(
                        PopupMenuItem::new(s::WALK_MERGES_ONLY)
                            .checked(merges_only)
                            .on_click(move |_, _, cx| {
                                let _ = e.update(cx, |t, cx| t.toggle_merges_only(cx));
                            }),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::new(s::SHOW_EVERYTHING)
                            .disabled(!filtered)
                            .on_click(move |_, _, cx| {
                                let _ = c.update(cx, |t, cx| t.set_walk(Walk::default(), cx));
                            }),
                    )
                })),
                !(!filtered),
            ))
            .child(self.render_views_button(cx))
            .children(chips.into_iter().enumerate().map(|(i, (text, w))| {
                div()
                    .flex()
                    .flex_shrink(1.)
                    .min_w_0()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .radius_box()
                    .bg(theme.secondary)
                    .child(clip(("filter-chip", i), text).text_xs())
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary(
                            ("filter-clear", i),
                            // Small: a Regular button is taller than the fixed graph bar.
                            crate::ui::button::Size::Small,
                        )
                        .label("×")
                        .tooltip(s::CLEAR_FILTER)
                        .on_click(cx.listener(move |this, _, _, cx| this.set_walk(w.clone(), cx))),
                        true,
                    ))
            }))
            .when(flat, |d| {
                d.child(
                    clip("filter-flat", s::FILTER_FLAT)
                        .flex_shrink(1.)
                        .text_xs()
                        .text_color(theme.muted_foreground),
                )
            })
            .into_any_element()
    }

    /// The graph bar's "Views" menu: each saved view, then save and delete.
    fn render_views_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let views = self.saved_views();
        let weak = cx.entity().downgrade();
        crate::ui::toolbar::pointer(
            crate::ui::button::icon(
                "graph-views",
                crate::ui::icons::SAVED_VIEWS,
                s::VIEWS,
                false,
            )
            .tooltip(s::VIEWS_TIP)
            .dropdown_menu(crate::ui::menus::full(move |menu: Menu, _, _| {
                let mut menu = menu;
                // Each view: its name loads it; the bin on its right deletes it (the press on the
                // bin stops there, so it never also loads the view).
                for (i, v) in views.iter().enumerate() {
                    let (open, name) = (weak.clone(), v.name.clone());
                    let (del, label) = (weak.clone(), v.name.clone());
                    menu = menu.item(
                        PopupMenuItem::element(move |_, _| {
                            let (del, gone) = (del.clone(), label.clone());
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .w_full()
                                .child(clip(("view-name", i), label.clone()).flex_1())
                                .child(crate::ui::toolbar::pointer(
                                    crate::ui::button::icon(
                                        ("view-delete", i),
                                        crate::ui::icons::DELETE,
                                        s::view_delete(&label),
                                        false,
                                    )
                                    .on_click(
                                        move |_, _, cx| {
                                            cx.stop_propagation();
                                            let gone = gone.clone();
                                            let _ = del.update(cx, |t, cx| t.delete_view(gone, cx));
                                        },
                                    ),
                                    true,
                                ))
                        })
                        .on_click(move |_, _, cx| {
                            let _ = open.update(cx, |t, cx| t.apply_view(&name, cx));
                        }),
                    );
                }
                if !views.is_empty() {
                    menu = menu.separator();
                }
                let w = weak.clone();
                menu = menu.item(
                    PopupMenuItem::new(s::VIEW_SAVE).on_click(move |_, win, cx| {
                        let _ = w.update(cx, |t, cx| t.save_view(win, cx));
                    }),
                );
                menu
            })),
            true,
        )
    }

    // File history, blame, compare

    pub(super) fn open_file_history(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        self.close_diff(cx);
        self.pr_view = None;
        self.issue_view = None;
        self.explore = Some(Explore::History {
            path: path.clone(),
            items: None,
            selected: None,
        });
        cx.spawn(async move |this, cx| {
            let result = {
                let path = path.clone();
                async move { repo.file_history(&path).await }.await
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(Explore::History { path: p, items, .. }) = this.explore.as_mut()
                    && *p == path
                {
                    *items = Some(result.map_err(|e| super::branches::error_text(&e)));
                    let wanted = match items {
                        Some(Ok(list)) => list
                            .iter()
                            .take(50)
                            .map(|f| (f.commit.author_email.clone(), f.commit.id.clone()))
                            .collect(),
                        _ => Vec::new(),
                    };
                    this.request_avatars(wanted, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn open_blame(
        &mut self,
        rev: Option<String>,
        path: String,
        ignore_ws: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        self.close_diff(cx);
        self.pr_view = None;
        self.issue_view = None;
        self.explore = Some(Explore::Blame {
            rev: rev.clone(),
            path: path.clone(),
            ignore_ws,
            blame: None,
            colours: None,
        });
        cx.spawn(async move |this, cx| {
            let result = {
                let (rev, path) = (rev.clone(), path.clone());
                async move { repo.blame(rev.as_deref(), &path, ignore_ws).await }.await
            };
            // The file's lines, coloured as one text so comments and strings that span lines
            // come out right.
            let text = match &result {
                Ok(b) if crate::app::syntax::known(&path) => Some(
                    b.lines
                        .iter()
                        .map(|l| l.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
                _ => None,
            };
            let colours = match text {
                Some(text) => {
                    let p = path.clone();
                    cx.background_spawn(async move { crate::app::syntax::lines(&p, &text) })
                        .await
                        .map(std::sync::Arc::new)
                }
                None => None,
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(Explore::Blame {
                    rev: r,
                    path: p,
                    ignore_ws: w,
                    blame,
                    colours: c,
                }) = this.explore.as_mut()
                    && *r == rev
                    && *p == path
                    && *w == ignore_ws
                {
                    *blame = Some(result.map_err(|e| super::branches::error_text(&e)));
                    *c = colours;
                    let wanted = match blame {
                        Some(Ok(b)) => b
                            .commits
                            .iter()
                            .map(|c| (c.author_mail.clone(), c.id.clone()))
                            .collect(),
                        _ => Vec::new(),
                    };
                    this.request_avatars(wanted, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Compares two revisions the way Ctrl+clicking the second one's row does (maintainer,
    /// 2026-12-22): both rows are picked and the right panel lists what the run between them
    /// changes. A commit further down than the graph has read is paged in first.
    pub(super) fn pick_pair(&mut self, a: String, b: String, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        cx.spawn(async move |this, cx| {
            let pair = async {
                let mut ids = Vec::new();
                for rev in [&a, &b] {
                    match repo.resolve_commit(rev).await {
                        Ok(id) => ids.push(id),
                        Err(_) => return Err(crate::msg!("not-a-revision-rev", rev)),
                    }
                }
                Ok(ids)
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                match pair {
                    Ok(ids) if ids[0] == ids[1] => {
                        this.op_notice = Some(s::SAME_REVISIONS.to_string())
                    }
                    Ok(ids) => {
                        this.pending_pair = Some((ids[0].clone(), ids[1].clone()));
                        this.finish_pair(cx);
                    }
                    Err(e) => this.op_notice = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Picks the waiting pair once both its commits are in the graph; until then, jumps to the
    /// one still missing (which reads further pages).
    fn finish_pair(&mut self, cx: &mut Context<Self>) {
        let (Some((a, b)), Some(state)) = (self.pending_pair.clone(), self.repo.as_ref()) else {
            return;
        };
        let missing = [&a, &b]
            .into_iter()
            .find(|id| !state.commits.iter().any(|c| c.id == **id));
        if let Some(id) = missing {
            self.jump_to_commit(id.clone(), true, cx);
            if self.pending_jump.is_none() {
                self.pending_pair = None; // Not in the graph at all: the jump said so.
            }
            return;
        }
        self.pending_pair = None;
        self.issue_view = None;
        self.jump_to_commit(b.clone(), true, cx);
        self.pick_anchor = None;
        self.marked = vec![a, b];
        self.load_picked(cx);
    }

    /// "Compare with…": asks for the other side.
    pub(super) fn compare_with(&mut self, a: String, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt(
            window,
            cx,
            s::COMPARE_TITLE.get(),
            vec![(s::COMPARE_FIELD.get(), String::new())],
            s::COMPARE.get(),
            move |this, v, _, cx| {
                if !v[0].is_empty() {
                    this.pick_pair(a.clone(), v[0].clone(), cx);
                }
            },
        );
    }

    /// Compares a branch (or commit) with the checked-out one.
    pub(super) fn compare_with_current(
        &mut self,
        a: String,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_pair(a, "HEAD".into(), cx);
    }

    /// "Checkout file from here": puts the file as it is in `rev` into the working tree and the
    /// index, asking first when that overwrites changes.
    pub(super) fn checkout_file(
        &mut self,
        rev: String,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dirty = self.repo.as_ref().is_some_and(|s| {
            s.status
                .as_ref()
                .is_some_and(|st| st.files.iter().any(|f| f.path == path))
        });
        let run = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let (rev, path) = (rev.clone(), path.clone());
            this.doing(s::RESTORING_FILE, "");
            this.run_write(
                window,
                cx,
                move |r| async move {
                    let r = &r;
                    {
                        r.checkout_file(&rev, &path)
                            .await
                            .map_err(|e| super::branches::error_text(&e))
                    }
                },
                |_, _, _| {},
            );
        };
        if dirty {
            let what = self.checkout_description(cx);
            self.confirm(
                window,
                cx,
                s::CHECKOUT_FILE_TITLE.get(),
                what,
                s::CHECKOUT_FILE_OK.get(),
                run,
            );
        } else {
            run(self, window, cx);
        }
    }

    fn checkout_description(&self, _: &App) -> String {
        crate::msg!("checkout-file-body-whole")
    }

    /// The items every file menu gains: history, blame, take the file from this revision, copy
    /// its GitHub link. `rev` is the commit the list belongs to (`None` for the working tree);
    /// `gone` when the file does not exist in it.
    pub(super) fn file_explore_items(
        &self,
        rev: Option<String>,
        path: &str,
        gone: bool,
        cx: &mut Context<Self>,
    ) -> impl Fn(Menu) -> Menu + 'static + use<> {
        let weak = cx.entity().downgrade();
        let state = self.repo.as_ref().expect("repo open");
        let github = state.github_repo.clone();
        let link_rev = rev
            .clone()
            .or_else(|| state.status.as_ref().and_then(|s| s.branch.oid.clone()));
        let path = path.to_string();
        move |menu: Menu| {
            let item = |label: &'static str, f: Act| {
                let weak = weak.clone();
                crate::ui::menus::item(label).on_click(move |_, window, cx| {
                    let f = f.clone();
                    let _ = weak.update(cx, |this, cx| f(this, window, cx));
                })
            };
            let (p1, p2, p3) = (path.clone(), path.clone(), path.clone());
            let (r2, r3) = (rev.clone(), rev.clone());
            let mut menu = menu
                .separator()
                .item(item(
                    s::FILE_HISTORY.get(),
                    Rc::new(move |t, _, cx| t.open_file_history(p1.clone(), cx)),
                ))
                .item(
                    item(
                        s::BLAME.get(),
                        Rc::new(move |t, _, cx| t.open_blame(r2.clone(), p2.clone(), false, cx)),
                    )
                    .disabled(gone),
                );
            if let Some(r3) = r3 {
                menu = menu.item(
                    item(
                        s::CHECKOUT_FILE_HERE.get(),
                        Rc::new(move |t, w, cx| t.checkout_file(r3.clone(), p3.clone(), w, cx)),
                    )
                    .disabled(gone),
                );
            }
            let link = match (&github, &link_rev) {
                (Some(g), Some(r)) if !gone => Some(github_file_url(g, r, &path, None)),
                _ => None,
            };
            menu.item(match link {
                Some(l) => crate::ui::menus::item(s::COPY_FILE_LINK).on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(l.clone()))
                }),
                None => crate::ui::menus::item(s::COPY_FILE_LINK).disabled(true),
            })
        }
    }

    /// A short name for a revision: a branch or tag name as typed, else the short id.
    fn rev_name(&self, rev: &str) -> String {
        if crate::git::oid::is_full_id(rev) {
            crate::git::oid::short(rev, self.abbrev()).to_string()
        } else {
            rev.to_string()
        }
    }

    fn message_line(&self, text: &str, cx: &mut Context<Self>) -> AnyElement {
        crate::ui::pattern::empty(text.to_string(), cx).into_any_element()
    }

    // Links in messages
}

/// The commit menu's explore items: compare with a typed revision, and browse.
pub(super) fn commit_explore_items(menu: Menu, weak: &WeakEntity<Tab>, id: &str) -> Menu {
    menu.item(commit_action(
        weak,
        s::COMPARE_WITH.get(),
        id,
        Tab::compare_with,
    ))
    .item(commit_action(
        weak,
        s::BROWSE_FILES.get(),
        id,
        |t, id, _, cx| t.browse_at(id, cx),
    ))
}

/// A ref menu's explore items: show only, also show, hide, compare.
pub(super) fn ref_explore_items(
    menu: Menu,
    weak: &WeakEntity<Tab>,
    r: &crate::git::refs::Ref,
    soloing: bool,
    window: &mut Window,
    cx: &mut Context<Menu>,
) -> Menu {
    let Some(full) = full_ref(r) else {
        return menu;
    };
    let item = |label: &'static str, f: Act| {
        let weak = weak.clone();
        crate::ui::menus::item(label).on_click(move |_, window, cx| {
            let f = f.clone();
            let _ = weak.update(cx, |this, cx| f(this, window, cx));
        })
    };
    let (f1, f2, f3) = (full.clone(), full.clone(), full);
    let (n1, n2) = (r.name.clone(), r.name.clone());
    let m = menu
        .separator()
        .item(item(
            s::SOLO_BRANCH.get(),
            Rc::new(move |t, _, cx| t.solo_ref(f1.clone(), false, cx)),
        ))
        .when(soloing, |m| {
            m.item(item(
                s::SOLO_ADD.get(),
                Rc::new(move |t, _, cx| t.solo_ref(f2.clone(), true, cx)),
            ))
        })
        .item(item(
            s::HIDE_BRANCH.get(),
            Rc::new(move |t, _, cx| t.hide_ref(f3.clone(), cx)),
        ));
    let weak = weak.clone();
    crate::ui::menus::sub(m, s::COMPARE_SUBMENU.get(), window, cx, move |m, _, _| {
        let item = |label: &'static str, f: Act| {
            let weak = weak.clone();
            crate::ui::menus::item(label).on_click(move |_, window, cx| {
                let f = f.clone();
                let _ = weak.update(cx, |this, cx| f(this, window, cx));
            })
        };
        let (n1, n2) = (n1.clone(), n2.clone());
        m.item(item(
            s::COMPARE_WITH_CURRENT.get(),
            Rc::new(move |t, w, cx| t.compare_with_current(n1.clone(), w, cx)),
        ))
        .item(item(
            s::COMPARE_WITH.get(),
            Rc::new(move |t, w, cx| t.compare_with(n2.clone(), w, cx)),
        ))
    })
}
