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
use crate::git::compare::Comparison;
use crate::git::file_history::FileCommit;
use crate::git::history::github_file_url;
use crate::git::log::{self, Walk};
use crate::git::runner::Progress;
use crate::git::search::{Field, Query};
use crate::ui::labels::clip_with_tip;
use crate::ui::zoom::px;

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
    },
    Compare {
        a: String,
        b: String,
        result: Option<Result<Comparison, String>>,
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
        Field::Message => s::SEARCH_MESSAGE,
        Field::Author => s::SEARCH_AUTHOR,
        Field::Id => s::SEARCH_ID,
        Field::Changes => s::SEARCH_CHANGES,
        Field::ChangedLines => s::SEARCH_CHANGED_LINES,
        Field::Path => s::SEARCH_PATH,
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

    pub(super) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.repo.is_none() {
            return;
        }
        if self.search.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(s::SEARCH_PLACEHOLDER));
            let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| match ev {
                InputEvent::PressEnter { .. } => this.start_search(cx),
                InputEvent::Change => this.search_after_pause(cx),
                _ => {}
            });
            self.search = Some(SearchBar {
                input,
                field: Field::default(),
                match_case: false,
                regex: false,
                whole_word: false,
                ran: None,
                results: Vec::new(),
                set: HashSet::new(),
                more: false,
                running: None,
                error: None,
                current: None,
                advance: false,
                typing: None,
                _sub: sub,
            });
        }
        // The graph shows the matches.
        self.explore = None;
        self.close_diff(cx);
        if let Some(bar) = &self.search {
            bar.input.update(cx, |i, cx| i.focus(window, cx));
        }
        cx.notify();
    }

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

    /// Starts a new search for `q` (or clears the matches when it is empty).
    fn run_search(&mut self, q: Option<Query>, cx: &mut Context<Self>) {
        let Some(bar) = self.search.as_mut() else {
            return;
        };
        bar.typing = None;
        if let Some(p) = bar.running.take() {
            p.cancel();
        }
        bar.ran = q;
        bar.results.clear();
        bar.set.clear();
        bar.current = None;
        bar.more = false;
        bar.error = None;
        bar.advance = false;
        if bar.ran.is_some() {
            self.fetch_results(0, cx);
        }
        cx.notify();
    }

    /// Reads one page of matches off the UI thread; a newer search cancels it.
    fn fetch_results(&mut self, skip: usize, cx: &mut Context<Self>) {
        let (Some(bar), Some(state)) = (self.search.as_mut(), self.repo.as_ref()) else {
            return;
        };
        let Some(q) = bar.ran.clone() else {
            return;
        };
        let progress = Progress::default();
        bar.running = Some(progress.clone());
        let repo = state.repo.clone();
        let mut walk = state.walk.clone();
        walk.private_refs = self.settings.show_private_refs;
        let tips: Vec<String> = state.stashes.iter().map(|s| s.id.clone()).collect();
        cx.spawn(async move |this, cx| {
            let result = {
                let (q, progress) = (q.clone(), progress.clone());
                cx.background_spawn(
                    async move { repo.search(&q, &walk, &tips, skip, &progress).await },
                )
                .await
            };
            let _ = this.update(cx, |this, cx| {
                let Some(bar) = this.search.as_mut() else {
                    return;
                };
                if bar.ran.as_ref() != Some(&q) || progress.is_cancelled() {
                    return;
                }
                bar.running = None;
                match result {
                    Ok((ids, more)) => {
                        bar.more = more;
                        bar.set.extend(ids.iter().cloned());
                        bar.results.extend(ids);
                        if bar.current.is_none() && !bar.results.is_empty() {
                            bar.current = Some(0);
                            let id = bar.results[0].clone();
                            this.jump_to_commit(id, false, cx);
                        } else if std::mem::take(&mut bar.advance) {
                            this.search_step(1, cx);
                        }
                    }
                    Err(GitError::Cancelled) => {}
                    Err(e) => bar.error = Some(super::branches::error_text(&e)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Moves to the next (`1`) or previous (`-1`) match, reading more matches when needed.
    pub(super) fn search_step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(bar) = self.search.as_mut() else {
            return;
        };
        if bar.results.is_empty() {
            return;
        }
        let len = bar.results.len() as isize;
        let cur = bar.current.map_or(-1, |c| c as isize);
        let mut next = cur + delta;
        if next >= len {
            if bar.more {
                if bar.running.is_none() {
                    bar.advance = true;
                    let skip = bar.results.len();
                    self.fetch_results(skip, cx);
                }
                return;
            }
            next = 0;
        } else if next < 0 {
            next = len - 1;
        }
        bar.current = Some(next as usize);
        let id = bar.results[next as usize].clone();
        self.jump_to_commit(id, false, cx);
        cx.notify();
    }

    pub(super) fn render_search_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bar = self.search.as_ref()?;
        let theme = cx.theme().clone();
        let weak = cx.entity().downgrade();
        let count = if bar.running.is_some() && bar.results.is_empty() {
            s::SEARCHING.to_string()
        } else if let Some(e) = &bar.error {
            e.clone()
        } else if bar.ran.is_none() {
            String::new()
        } else if bar.results.is_empty() {
            s::NO_MATCHES.to_string()
        } else {
            format!(
                "{} {} {}{}",
                bar.current.map_or(0, |c| c + 1),
                s::MATCHES_OF,
                bar.results.len(),
                if bar.more { "+" } else { "" }
            )
        };
        let field = bar.field;
        Some(
            div()
                .key_context("SearchBar")
                .on_action(cx.listener(|this, _: &CloseSearch, w, cx| this.close_search(w, cx)))
                // The graph area under the bar focuses the graph on a press; stop the press here so
                // a click into the box (or its buttons) keeps the focus the box just took.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_action(cx.listener(|this, _: &SearchBoxNext, _, cx| this.search_step(1, cx)))
                .on_action(cx.listener(|this, _: &SearchBoxPrev, _, cx| this.search_step(-1, cx)))
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(120.))
                        .child(Input::new(&bar.input).cleanable(true).id("search-input")),
                )
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("search-field", crate::ui::button::Size::Regular)
                        .label(field_label(field))
                        .dropdown_caret(true)
                        .dropdown_menu(crate::ui::menus::full(move |menu: Menu, _, _| {
                            let mut menu = menu;
                            for f in Field::ALL {
                                let weak = weak.clone();
                                menu = menu.item(
                                    PopupMenuItem::new(field_label(f))
                                        .checked(f == field)
                                        .on_click(move |_, _, cx| {
                                            let _ = weak.update(cx, |this, cx| {
                                                if let Some(b) = this.search.as_mut() {
                                                    b.field = f;
                                                }
                                                this.start_search(cx);
                                            });
                                        }),
                                );
                            }
                            menu
                        })),
                    true,
                ))
                .child(
                    crate::ui::button::icon(
                        "search-case",
                        crate::ui::icons::MATCH_CASE,
                        s::MATCH_CASE_TIP,
                        bar.match_case,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(b) = this.search.as_mut() {
                            b.match_case = !b.match_case;
                        }
                        this.start_search(cx);
                    })),
                )
                .child(
                    crate::ui::button::icon(
                        "search-regex",
                        crate::ui::icons::REGEX,
                        s::REGEX_TIP,
                        bar.regex,
                    )
                    .disabled(matches!(
                        field,
                        Field::Id | Field::Path | Field::ChangedLines
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(b) = this.search.as_mut() {
                            b.regex = !b.regex;
                        }
                        this.start_search(cx);
                    })),
                )
                .child(
                    crate::ui::button::icon(
                        "search-word",
                        crate::ui::icons::WHOLE_WORD,
                        s::WHOLE_WORD_TIP,
                        bar.whole_word,
                    )
                    .disabled(bar.regex || !matches!(field, Field::Message | Field::Author))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(b) = this.search.as_mut() {
                            b.whole_word = !b.whole_word;
                        }
                        this.start_search(cx);
                    })),
                )
                .child(
                    clip("search-count", count)
                        // "2 of 5" stays whole; only a long error gives way to the box.
                        .flex_shrink(if bar.error.is_some() { 1. } else { 0. })
                        .max_w(px(220.))
                        .px_1()
                        .text_xs()
                        .text_color(if bar.error.is_some() {
                            theme.danger
                        } else {
                            theme.muted_foreground
                        }),
                )
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::icon(
                        "search-prev",
                        crate::ui::icons::PREV_MATCH,
                        s::PREV_MATCH,
                        false,
                    )
                    .disabled(bar.results.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| this.search_step(-1, cx))),
                    !(bar.results.is_empty()),
                ))
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::icon(
                        "search-next",
                        crate::ui::icons::NEXT_MATCH,
                        s::NEXT_MATCH,
                        false,
                    )
                    .disabled(bar.results.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| this.search_step(1, cx))),
                    !(bar.results.is_empty()),
                ))
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::icon(
                        "search-close",
                        crate::ui::icons::CLOSE,
                        s::CLOSE_SEARCH,
                        false,
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.close_search(w, cx))),
                    true,
                ))
                .into_any_element(),
        )
    }

    /// A search ran and found something: rows that do not match are dimmed.
    pub(super) fn search_has_matches(&self) -> bool {
        self.search
            .as_ref()
            .is_some_and(|b| b.ran.is_some() && !b.results.is_empty())
    }

    /// Whether a graph row is a search match, and the match shown now.
    pub(super) fn search_hit(&self, id: &str) -> (bool, bool) {
        let Some(bar) = self.search.as_ref() else {
            return (false, false);
        };
        let hit = bar.set.contains(id);
        let current = hit
            && bar
                .current
                .and_then(|c| bar.results.get(c))
                .is_some_and(|c| c == id);
        (hit, current)
    }

    // Jumping to a commit

    /// Selects a commit in the graph and scrolls to it, loading more pages until it is there.
    /// `id` is a full id. With `say`, a commit the graph does not have is reported.
    pub(super) fn jump_to_commit(&mut self, id: String, say: bool, cx: &mut Context<Self>) {
        self.explore = None;
        self.pr_view = None;
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        if let Some(ix) = state.commits.iter().position(|c| c.id == id) {
            self.pending_jump = None;
            self.graph_scroll
                .scroll_to_item(ix + 1, ScrollStrategy::Center);
            self.select(Selection::Commit(ix), cx);
            return;
        }
        if state.more {
            self.pending_jump = Some((id, say));
            self.load_more(cx);
        } else {
            self.pending_jump = None;
            if say {
                self.op_notice = Some(s::NOT_IN_GRAPH.to_string());
            }
        }
        cx.notify();
    }

    /// After a page arrives: carries on with a jump waiting for its commit.
    pub(super) fn continue_jump(&mut self, cx: &mut Context<Self>) {
        if let Some((id, say)) = self.pending_jump.take() {
            self.jump_to_commit(id, say, cx);
        }
    }

    /// Jumps to a revision named by a short id or a ref (a link in a message, a pull request's
    /// commit): resolved by git first.
    pub(super) fn jump_to_rev(&mut self, rev: String, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if let Some(c) = state.commits.iter().find(|c| c.id.starts_with(&rev)) {
            let id = c.id.clone();
            self.jump_to_commit(id, true, cx);
            return;
        }
        let repo = state.repo.clone();
        cx.spawn(async move |this, cx| {
            let id = cx
                .background_spawn(async move { repo.resolve_commit(&rev).await })
                .await;
            let _ = this.update(cx, |this, cx| match id {
                Ok(id) => this.jump_to_commit(id, true, cx),
                Err(_) => {
                    this.op_notice = Some(s::NOT_ON_COMPUTER.to_string());
                    cx.notify();
                }
            });
        })
        .detach();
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
            (s::VIEW_SAVE_TITLE, s::SAVE),
            vec![(s::VIEW_NAME_FIELD, String::new())],
            |v| (!crate::app::views::valid_name(&v[0])).then_some(s::VIEW_NAME_NEEDED),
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
            s::FILTER_AUTHOR_TITLE,
            vec![(s::FILTER_AUTHOR_FIELD, current)],
            s::APPLY,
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
            s::FILTER_DATES_TITLE,
            vec![
                (s::FILTER_FROM, w.since.unwrap_or_default()),
                (s::FILTER_TO, w.until.unwrap_or_default()),
            ],
            s::APPLY,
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
            chips.push((format!("{}: {}", s::FILTER_ONLY, names.join(", ")), w));
        }
        if !walk.hide.is_empty() {
            let mut w = walk.clone();
            w.hide.clear();
            let names: Vec<String> = walk.hide.iter().map(|f| name(f)).collect();
            chips.push((format!("{}: {}", s::FILTER_HIDDEN, names.join(", ")), w));
        }
        if let Some(a) = &walk.author {
            let mut w = walk.clone();
            w.author = None;
            chips.push((format!("{}: {a}", s::FILTER_BY), w));
        }
        if walk.since.is_some() || walk.until.is_some() {
            let mut w = walk.clone();
            w.since = None;
            w.until = None;
            let text = [
                walk.since
                    .as_ref()
                    .map(|d| format!("{} {d}", s::FILTER_FROM_SHORT)),
                walk.until
                    .as_ref()
                    .map(|d| format!("{} {d}", s::FILTER_TO_SHORT)),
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
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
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
                            crate::ui::button::Size::Regular,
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
        self.explore = Some(Explore::History {
            path: path.clone(),
            items: None,
            selected: None,
        });
        cx.spawn(async move |this, cx| {
            let result = {
                let path = path.clone();
                cx.background_spawn(async move { repo.file_history(&path).await })
                    .await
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
        self.explore = Some(Explore::Blame {
            rev: rev.clone(),
            path: path.clone(),
            ignore_ws,
            blame: None,
        });
        cx.spawn(async move |this, cx| {
            let result = {
                let (rev, path) = (rev.clone(), path.clone());
                cx.background_spawn(
                    async move { repo.blame(rev.as_deref(), &path, ignore_ws).await },
                )
                .await
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(Explore::Blame {
                    rev: r,
                    path: p,
                    ignore_ws: w,
                    blame,
                }) = this.explore.as_mut()
                    && *r == rev
                    && *p == path
                    && *w == ignore_ws
                {
                    *blame = Some(result.map_err(|e| super::branches::error_text(&e)));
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

    /// Compares two revisions after checking each names a commit.
    pub(super) fn open_compare(&mut self, a: String, b: String, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        self.close_diff(cx);
        self.pr_view = None;
        self.explore = Some(Explore::Compare {
            a: a.clone(),
            b: b.clone(),
            result: None,
        });
        cx.spawn(async move |this, cx| {
            let result = {
                let (a, b) = (a.clone(), b.clone());
                cx.background_spawn(async move {
                    for rev in [&a, &b] {
                        if repo.resolve_commit(rev).await.is_err() {
                            return Err(format!("{rev} {}", s::NOT_A_REVISION));
                        }
                    }
                    repo.compare(&a, &b)
                        .await
                        .map_err(|e| super::branches::error_text(&e))
                })
                .await
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(Explore::Compare {
                    a: x,
                    b: y,
                    result: r,
                }) = this.explore.as_mut()
                    && *x == a
                    && *y == b
                {
                    *r = Some(result);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// "Compare with…": asks for the other side.
    pub(super) fn compare_with(&mut self, a: String, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt(
            window,
            cx,
            s::COMPARE_TITLE,
            vec![(s::COMPARE_FIELD, String::new())],
            s::COMPARE,
            move |this, v, _, cx| {
                if !v[0].is_empty() {
                    this.open_compare(a.clone(), v[0].clone(), cx);
                }
            },
        );
    }

    /// Compares a branch (or commit) with the checked-out one: the current branch on the left.
    pub(super) fn compare_with_current(
        &mut self,
        b: String,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_compare("HEAD".into(), b, cx);
    }

    pub(super) fn compare_marked(&mut self, _: String, _: &mut Window, cx: &mut Context<Self>) {
        if let [a, b] = self.marked.as_slice() {
            let (a, b) = (a.clone(), b.clone());
            self.open_compare(a, b, cx);
        }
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
                s::CHECKOUT_FILE_TITLE,
                what,
                s::CHECKOUT_FILE_OK,
                run,
            );
        } else {
            run(self, window, cx);
        }
    }

    fn checkout_description(&self, _: &App) -> String {
        format!("{} {}", s::CHECKOUT_FILE_BODY, s::CHECKOUT_FILE_BODY_END)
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
                    s::FILE_HISTORY,
                    Rc::new(move |t, _, cx| t.open_file_history(p1.clone(), cx)),
                ))
                .item(
                    item(
                        s::BLAME,
                        Rc::new(move |t, _, cx| t.open_blame(r2.clone(), p2.clone(), false, cx)),
                    )
                    .disabled(gone),
                );
            if let Some(r3) = r3 {
                menu = menu.item(
                    item(
                        s::CHECKOUT_FILE_HERE,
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

    pub(super) fn render_explore(&mut self, cx: &mut Context<Self>) -> AnyElement {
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

    /// One commit row in the explore lists: picture, short id, subject, author, date.
    fn commit_line(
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

    fn render_browse(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(Explore::Browse { rev, files }) = self.explore.as_ref() else {
            return div().into_any_element();
        };
        let list = match files {
            None => return self.message_line(s::LOADING, cx),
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

    fn render_history_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(Explore::History {
            items, selected, ..
        }) = self.explore.as_ref()
        else {
            return div().into_any_element();
        };
        let list = match items {
            None => return self.message_line(s::LOADING, cx),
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

    fn render_blame(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(Explore::Blame { blame, path, .. }) = self.explore.as_ref() else {
            return div().into_any_element();
        };
        let b = match blame {
            None => return self.message_line(s::LOADING, cx),
            Some(Err(e)) => return self.message_line(e, cx),
            Some(Ok(b)) => Rc::new(b.clone()),
        };
        let path = path.clone();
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
                                        Vec::new(),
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

    fn render_compare(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(Explore::Compare { a, b, result }) = self.explore.as_ref() else {
            return div().into_any_element();
        };
        let c = match result {
            None => return self.message_line(s::LOADING, cx),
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

    // Links in messages

    /// A commit message with its web addresses, commit ids and `#n` clickable.
    pub(super) fn render_message(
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

/// The commit menu's explore items: compare and the two marked commits.
pub(super) fn commit_explore_items(
    menu: Menu,
    weak: &WeakEntity<Tab>,
    id: &str,
    marked: usize,
) -> Menu {
    menu.item(commit_action(weak, s::COMPARE_WITH, id, Tab::compare_with))
        .item(commit_action(weak, s::COMPARE_MARKED, id, Tab::compare_marked).disabled(marked != 2))
        .item(commit_action(weak, s::BROWSE_FILES, id, |t, id, _, cx| {
            t.browse_at(id, cx)
        }))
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
            s::SOLO_BRANCH,
            Rc::new(move |t, _, cx| t.solo_ref(f1.clone(), false, cx)),
        ))
        .when(soloing, |m| {
            m.item(item(
                s::SOLO_ADD,
                Rc::new(move |t, _, cx| t.solo_ref(f2.clone(), true, cx)),
            ))
        })
        .item(item(
            s::HIDE_BRANCH,
            Rc::new(move |t, _, cx| t.hide_ref(f3.clone(), cx)),
        ));
    let weak = weak.clone();
    crate::ui::menus::sub(m, s::COMPARE_SUBMENU, window, cx, move |m, _, _| {
        let item = |label: &'static str, f: Act| {
            let weak = weak.clone();
            crate::ui::menus::item(label).on_click(move |_, window, cx| {
                let f = f.clone();
                let _ = weak.update(cx, |this, cx| f(this, window, cx));
            })
        };
        let (n1, n2) = (n1.clone(), n2.clone());
        m.item(item(
            s::COMPARE_WITH_CURRENT,
            Rc::new(move |t, w, cx| t.compare_with_current(n1.clone(), w, cx)),
        ))
        .item(item(
            s::COMPARE_WITH,
            Rc::new(move |t, w, cx| t.compare_with(n2.clone(), w, cx)),
        ))
    })
}
