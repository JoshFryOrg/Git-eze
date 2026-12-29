//! The Updates page's words about each program: what it is for, and "What's new", the changes its
//! maker wrote for the versions since the one installed (`updates::notes`), read when asked.

use super::*;
use crate::ui::zoom::px;
use crate::updates::release::Platform;
use crate::updates::{self, Tool, ToolStatus, notes};

/// The open "What's new", one at a time.
pub(super) struct Notes {
    tool: Tool,
    /// Which reading this is: closing and opening another must not show a late answer.
    asked: u64,
    shown: Shown,
}

enum Shown {
    Reading,
    /// Markdown.
    Text(SharedString),
    Failed(String),
}

/// What a program is for, in a line under its name.
pub(super) fn purpose(t: Tool) -> &'static str {
    match t {
        Tool::App => s::UPD_FOR_APP,
        Tool::Git => s::UPD_FOR_GIT,
        Tool::Gh => s::UPD_FOR_GH,
        Tool::Josh => s::UPD_FOR_JOSH,
        Tool::Claude => s::UPD_FOR_CLAUDE,
        Tool::Codex => s::UPD_FOR_CODEX,
    }
    .get()
}

impl Tab {
    /// Opens "What's new" for `tool`, or closes it.
    pub(super) fn toggle_update_notes(&mut self, st: &ToolStatus, cx: &mut Context<Self>) {
        let tool = st.tool;
        let Some(page) = self.updates_page.as_mut() else {
            return;
        };
        cx.notify();
        if page.notes.take().is_some_and(|n| n.tool == tool) {
            return;
        }
        let (Some(repo), Some(latest)) = (
            updates::source_repo(tool, Platform::current()),
            st.latest_version(),
        ) else {
            return;
        };
        page.notes_asked += 1;
        let asked = page.notes_asked;
        page.notes = Some(Notes {
            tool,
            asked,
            shown: Shown::Reading,
        });
        let installed = st.installed.clone();
        let (gh, log) = (self.settings.gh(), self.log.clone());
        cx.spawn(async move |this, cx| {
            let data = crate::app::settings::data_dir();
            let from = updates::direct::source(&gh, &log, data).await;
            let read = notes::read(&from, repo, installed.as_deref(), &latest).await;
            let shown = match read {
                Ok(n) if n.is_empty() => Shown::Text(s::UPD_NOTES_NONE.get().into()),
                Ok(n) => Shown::Text(notes::text(&n, s::UPD_NOTES_NONE.get()).into()),
                Err(e) => Shown::Failed(super::updates::error_message(&e)),
            };
            let _ = this.update(cx, |t, cx| {
                let page = t.updates_page.as_mut();
                if let Some(n) = page.and_then(|p| p.notes.as_mut())
                    && n.asked == asked
                {
                    n.shown = shown;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The button at a row's end; nothing where no notes can be read.
    pub(super) fn render_notes_button(
        &self,
        st: &ToolStatus,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        updates::source_repo(st.tool, Platform::current())?;
        st.latest.as_ref()?;
        let open = self.notes_of(st.tool).is_some();
        let st = st.clone();
        let button = crate::ui::button::ghost(
            ("upd-notes", st.tool as usize),
            crate::ui::button::Size::Small,
        )
        .label(match open {
            true => s::UPD_NOTES_HIDE,
            false => s::UPD_WHATS_NEW,
        })
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_update_notes(&st, cx)));
        Some(crate::ui::toolbar::pointer(button, true).into_any_element())
    }

    fn notes_of(&self, tool: Tool) -> Option<&Notes> {
        let open = self.updates_page.as_ref()?.notes.as_ref();
        open.filter(|n| n.tool == tool)
    }

    /// The open notes, under their program's row.
    pub(super) fn render_notes(&self, tool: Tool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let body = match &self.notes_of(tool)?.shown {
            Shown::Reading => div()
                .text_color(theme.muted_foreground)
                .child(s::UPD_NOTES_READING)
                .into_any_element(),
            Shown::Failed(why) => div()
                .text_color(theme.danger)
                .child(why.clone())
                .into_any_element(),
            Shown::Text(text) => {
                let repo = updates::source_repo(tool, Platform::current())?;
                let all = crate::ui::button::ghost("upd-notes-all", crate::ui::button::Size::Small)
                    .label(s::UPD_NOTES_ALL)
                    .icon(icons::OPEN_LINK)
                    .on_click(move |_, _, cx| cx.open_url(&notes::all_url(repo)));
                let id = ("upd-notes-text", tool as usize);
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(crate::ui::markdown::view(id, text, None))
                    .child(div().flex().child(crate::ui::toolbar::pointer(all, true)))
                    .into_any_element()
            }
        };
        Some(
            div()
                .debug_selector(|| "upd-notes-open".into())
                .my_2()
                // A line of text is comfortable to read up to about here.
                .max_w(px(800.))
                .p_3()
                .border_1()
                .border_color(theme.border)
                .radius_box()
                // The rest of the list stays in reach under a long one.
                .child(
                    div()
                        .id("upd-notes-scroll")
                        .max_h(px(420.))
                        .overflow_y_scrollbar()
                        .child(body),
                )
                .into_any_element(),
        )
    }
}
