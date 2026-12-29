//! The search bar: running a search, stepping through hits, jumping to a commit.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    pub(in crate::ui::tab) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    /// Starts a new search for `q` (or clears the matches when it is empty).
    pub(in crate::ui::tab) fn run_search(&mut self, q: Option<Query>, cx: &mut Context<Self>) {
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
    pub(in crate::ui::tab) fn fetch_results(&mut self, skip: usize, cx: &mut Context<Self>) {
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
                async move { repo.search(&q, &walk, &tips, skip, &progress).await }.await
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
    pub(in crate::ui::tab) fn search_step(&mut self, delta: isize, cx: &mut Context<Self>) {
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

    pub(in crate::ui::tab) fn render_search_bar(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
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
            crate::msg!(
                "matches-of-at-least",
                current = bar.current.map_or(0, |c| c + 1),
                count = bar.results.len(),
                more = if bar.more { "+" } else { "" }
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

    /// Whether a graph row is a search match, and the match shown now.
    pub(in crate::ui::tab) fn search_hit(&self, id: &str) -> (bool, bool) {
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

    /// Selects a commit in the graph and scrolls to it, loading more pages until it is there.
    /// `id` is a full id. With `say`, a commit the graph does not have is reported.
    pub(in crate::ui::tab) fn jump_to_commit(
        &mut self,
        id: String,
        say: bool,
        cx: &mut Context<Self>,
    ) {
        self.explore = None;
        self.pr_view = None;
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        if let Some(ix) = state.commits.iter().position(|c| c.id == id) {
            self.pending_jump = None;
            self.graph_scroll
                .scroll_to_item(ix + 1 - state.wip_offset(), ScrollStrategy::Center);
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

    /// Jumps to a revision named by a short id or a ref (a link in a message, a pull request's
    /// commit): resolved by git first.
    pub(in crate::ui::tab) fn jump_to_rev(&mut self, rev: String, cx: &mut Context<Self>) {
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
            let id = async move { repo.resolve_commit(&rev).await }.await;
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
}
