//! "What happened here?" (N2d): one panel for a line of a file: who last changed it (blame),
//! every commit that changed it (`git log -L`), and the change request that brought the last
//! change in (its number from the merge or squash subject, its title through the `Forge`).

use gpui_kit::component::WindowExt as _;

use super::*;
use crate::git::why::LineCommit;
use crate::ui::button::{self, Size};

/// What the panel shows, read off the UI thread.
#[derive(Clone, Debug, Default)]
pub(super) struct WhyRead {
    pub history: Vec<LineCommit>,
    /// (number, title, url) of the change request; the title and url are empty when the
    /// provider could not be asked.
    pub change: Option<(u64, String, String)>,
}

/// The panel's lines. Pure.
pub(super) fn why_lines(path: &str, line: u32, r: &WhyRead, abbrev: usize) -> Vec<String> {
    let mut out = vec![s::why_heading(path, line)];
    match r.history.first() {
        Some(c) => out.push(s::why_last(
            &c.author,
            &crate::app::time::relative(c.time, crate::app::time::now()),
            &c.subject,
        )),
        None => out.push(s::WHY_UNCOMMITTED.to_string()),
    }
    match &r.change {
        Some((n, title, _)) if !title.is_empty() => out.push(s::why_change(*n, title)),
        Some((n, _, _)) => out.push(s::why_change(*n, "")),
        None => out.push(s::WHY_NO_CHANGE.to_string()),
    }
    if !r.history.is_empty() {
        out.push(String::new());
        out.push(s::WHY_HISTORY.to_string());
        for c in r.history.iter().take(12) {
            out.push(format!(
                "  {}  {}  ({})",
                crate::git::oid::short(&c.id, abbrev),
                c.subject,
                c.author
            ));
        }
    }
    out
}

impl Tab {
    /// Opens the panel for line `line` of `path` (as it is at HEAD).
    pub(super) fn what_happened(
        &mut self,
        path: String,
        line: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        let target = self
            .forge_target(cx)
            .filter(|t| t.kind.capabilities().change_requests && !t.repo.is_empty());
        let abbrev = self.abbrev();
        let p = path.clone();
        cx.spawn_in(window, async move |this, cx| {
            let read = cx
                .background_spawn(async move {
                    let history = repo.line_history(&p, line, line, 50).await?;
                    let change = match history.first() {
                        Some(c) => match repo.change_request_of(&c.id).await? {
                            None => None,
                            Some(n) => {
                                let detail = match target {
                                    Some(t) => t.open().change_request(n).await.ok(),
                                    None => None,
                                };
                                let (title, url) =
                                    detail.map(|d| (d.title, d.url)).unwrap_or_default();
                                Some((n, title, url))
                            }
                        },
                        None => None,
                    };
                    Ok::<_, crate::git::GitError>(WhyRead { history, change })
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match read {
                Ok(r) => this.show_why(path, line, r, abbrev, window, cx),
                Err(e) => {
                    this.op_error = Some(super::branches::error_text(&e));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn show_why(
        &mut self,
        path: String,
        line: u32,
        r: WhyRead,
        abbrev: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lines = why_lines(&path, line, &r, abbrev);
        let url = r
            .change
            .as_ref()
            .map(|c| c.2.clone())
            .filter(|u| !u.is_empty());
        let newest = r.history.first().map(|c| c.id.clone());
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let mut footer = crate::ui::pattern::dialog_footer().child(
                button::secondary("why-close", Size::Regular)
                    .label(s::CLOSE)
                    .on_click(|_, w, cx| w.close_dialog(cx)),
            );
            if let Some(id) = newest.clone() {
                let weak = weak.clone();
                footer = footer.child(
                    button::secondary("why-show", Size::Regular)
                        .label(s::SHOW_IN_GRAPH)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = weak.update(cx, |t, cx| t.jump_to_commit(id.clone(), true, cx));
                        }),
                );
            }
            if let Some(u) = url.clone() {
                footer = footer.child(
                    button::primary("why-open", Size::Regular)
                        .label(s::WHY_OPEN_CHANGE)
                        .on_click(move |_, _, cx| cx.open_url(&u)),
                );
            }
            dialog
                .title(s::WHY_TITLE)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .text_sm()
                        .children(lines.iter().map(|l| div().child(l.clone()))),
                )
                .footer(footer)
        });
    }

    /// The panel for the line selected in the open diff (its number in the new file, else the
    /// old one).
    pub(super) fn what_happened_in_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(src) = self.diff_open.clone() else {
            return;
        };
        let at = self.line_selection.map(|(_, head)| head);
        let line = at
            .and_then(|(h, i)| {
                self.diff_shown
                    .as_ref()?
                    .hunks
                    .get(h)?
                    .lines
                    .get(i)
                    .cloned()
            })
            .and_then(|l| l.new_no.or(l.old_no))
            .unwrap_or(1);
        self.what_happened(src.path().to_string(), line as u32, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{WhyRead, why_lines};
    use crate::git::why::LineCommit;

    #[test]
    fn the_panel_names_the_last_change_its_request_and_the_history() {
        let r = WhyRead {
            history: vec![LineCommit {
                id: "a".repeat(40),
                author: "Ann".into(),
                time: 0,
                subject: "change b".into(),
            }],
            change: Some((9, "Topic".into(), "https://x/9".into())),
        };
        let l = why_lines("f.rs", 2, &r, 7);
        assert!(l[0].contains("f.rs") && l[0].contains('2'));
        assert!(l[1].contains("Ann") && l[1].contains("change b"));
        assert!(l[2].contains("#9") && l[2].contains("Topic"));
        assert!(l.iter().any(|x| x.contains("aaaaaaa")));
        let none = why_lines("f.rs", 2, &WhyRead::default(), 7);
        assert_eq!(none.len(), 3);
    }
}
