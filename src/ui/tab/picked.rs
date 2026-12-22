//! The right panel when several commits are picked in the graph (Ctrl+click or Shift+click):
//! how many, a card for each, and the files they change together, oldest to newest
//! (decisions/multi-commit-diff.md). Clicking a file opens its diff across the whole run.

use super::*;
use crate::git::compare::Across;
use crate::ui::zoom::px;
use gpui_kit::component::Theme;

/// Picked commits shown as cards; the rest are counted, so the file list stays in view.
const CARDS_SHOWN: usize = 6;

/// The run the picks stand for, and its files once read.
pub(in crate::ui::tab) struct Picked {
    /// The oldest and newest picked commits.
    pub oldest: String,
    pub newest: String,
    /// `None` while git is asked.
    pub files: Option<Result<Across, String>>,
}

impl Tab {
    /// Reads the files the picked commits change together, when the picks have changed. A read
    /// still running for older picks is ignored when it lands.
    pub(in crate::ui::tab) fn load_picked(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let Some((oldest, newest)) = crate::app::picked::span(&self.marked, &state.commits)
            .map(|(o, n)| (o.id.clone(), n.id.clone()))
        else {
            self.picked = None;
            return;
        };
        if self
            .picked
            .as_ref()
            .is_some_and(|p| p.oldest == oldest && p.newest == newest)
        {
            return;
        }
        let repo = state.repo.clone();
        self.picked = Some(Picked {
            oldest: oldest.clone(),
            newest: newest.clone(),
            files: None,
        });
        cx.spawn(async move |this, cx| {
            let read = repo
                .files_across(&oldest, &newest)
                .await
                .map_err(|e| super::branches::error_text(&e));
            let _ = this.update(cx, |this, cx| {
                if let Some(p) = this.picked.as_mut()
                    && p.oldest == oldest
                    && p.newest == newest
                {
                    p.files = Some(read);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Drops the picks, back to one commit.
    pub(in crate::ui::tab) fn clear_picked(&mut self, cx: &mut Context<Self>) {
        self.marked.clear();
        self.picked = None;
        if let Some(state) = self.repo.as_mut()
            && state.compare.take().is_some()
        {
            self.close_diff(cx);
        }
        cx.notify();
    }

    /// The panel's content while two or more commits are picked, or `None` to show one commit.
    pub(in crate::ui::tab) fn render_picked(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.repo.as_ref()?;
        if let Some((id, files)) = &state.compare
            && let Some(c) = state.selected_commit().filter(|c| c.id == *id)
        {
            return Some(self.render_with_worktree(c, files, cx));
        }
        if self.marked.len() < 2 {
            return None;
        }
        let picked = self.picked.as_ref()?;
        let theme = cx.theme().clone();
        let cards = crate::app::picked::in_order(&self.marked, &state.commits);
        // Commits in the run that were not picked (D1: the run counts them).
        let run = crate::app::picked::run_len(&picked.newest, &picked.oldest, &state.commits)
            .unwrap_or(cards.len());
        let heading = |t: String| {
            div()
                .pt_2()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(t)
        };
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                "{} {}",
                cards.len(),
                s::PICKED_SELECTED
            )))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(s::PICKED_SHOWING),
            )
            .when(run > cards.len(), |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(s::PICKED_GAPS),
                )
            })
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::secondary("picked-one", crate::ui::button::Size::Small)
                    .label(s::PICKED_ONE)
                    .on_click(cx.listener(|this, _, _, cx| this.clear_picked(cx))),
                true,
            ));
        for (i, c) in cards.iter().take(CARDS_SHOWN).enumerate() {
            body = body.child(self.picked_card(i, c, &theme, cx));
        }
        if cards.len() > CARDS_SHOWN {
            body = body.child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("{} {}", cards.len() - CARDS_SHOWN, s::PICKED_MORE)),
            );
        }
        match &picked.files {
            None => Some(
                body.child(crate::ui::pattern::loading(s::LOADING, cx))
                    .into_any_element(),
            ),
            Some(Err(e)) => Some(
                body.child(div().text_color(theme.danger).child(e.clone()))
                    .into_any_element(),
            ),
            Some(Ok(across)) => {
                let entries: Vec<(String, String, PatchSource)> = across
                    .files
                    .iter()
                    .map(|f| {
                        (
                            f.status.to_string(),
                            f.path.clone(),
                            PatchSource::Between {
                                from: across.from.clone(),
                                to: across.to.clone(),
                                file: f.clone(),
                            },
                        )
                    })
                    .collect();
                let count = entries.len();
                let rows = self.file_rows("pfile", ListKind::Commit, entries, cx);
                Some(
                    body.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(heading(format!("{} ({count})", s::CHANGED_FILES)))
                            .child(self.view_toggle(cx)),
                    )
                    .children(rows)
                    .into_any_element(),
                )
            }
        }
    }

    /// The panel while a commit is compared with the working directory: the same shape as picked
    /// commits, with the working directory as the other pick.
    fn render_with_worktree(
        &self,
        c: &crate::git::log::Commit,
        files: &[crate::git::diff::ChangedFile],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let entries = files
            .iter()
            .map(|f| {
                (
                    f.status.to_string(),
                    f.path.clone(),
                    PatchSource::Compare {
                        id: c.id.clone(),
                        file: f.clone(),
                    },
                )
            })
            .collect();
        let rows = self.file_rows("wfile", ListKind::Commit, entries, cx);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(s::COMPARED_WITH_WORKTREE),
            )
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::secondary("picked-one", crate::ui::button::Size::Small)
                    .label(s::PICKED_ONE)
                    .on_click(cx.listener(|this, _, _, cx| this.clear_picked(cx))),
                true,
            ))
            .child(self.picked_card(0, c, &theme, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .pt_2()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground)
                            .child(format!("{} ({})", s::CHANGED_FILES, files.len())),
                    )
                    .child(self.view_toggle(cx)),
            )
            .when(files.is_empty(), |d| {
                d.child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child(s::NO_DIFFERENCES),
                )
            })
            .children(rows)
            .into_any_element()
    }

    /// One picked commit on one line: picture, subject and short id (the author and age are in
    /// the tooltip of the graph row). A click shows just it.
    fn picked_card(
        &self,
        i: usize,
        c: &crate::git::log::Commit,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = c.id.clone();
        div()
            .id(("picked-card", i))
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .radius_box()
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .cursor_pointer()
            .hover(|d| d.bg(theme.secondary_hover))
            .tooltip(crate::ui::menus::tip(s::PICKED_CARD_TIP))
            .on_click(cx.listener(move |this, _, _, cx| {
                let Some(ix) = this
                    .repo
                    .as_ref()
                    .and_then(|s| s.commits.iter().position(|c| c.id == id))
                else {
                    return;
                };
                this.clear_picked(cx);
                this.select(Selection::Commit(ix), cx);
            }))
            .child(avatar_face(
                self.avatars.get(&c.author_email),
                &c.author_name,
                px(20.),
                theme,
            ))
            .child(clip(("picked-subject", i), c.subject.clone()).flex_1())
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .font_family(theme.mono_font_family.clone())
                    .child(c.id[..8.min(c.id.len())].to_string()),
            )
            .into_any_element()
    }
}
