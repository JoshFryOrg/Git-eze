//! The guided bisect in the window (N2h): two commits picked from the graph's menu start it, a
//! banner shows what is left and answers each step (fine, has the problem, skip), or hands git a
//! test command. The git half is `git::bisect`, shared with `git-eze-cli bisect`.

use gpui_kit::component::Disableable as _;

use super::*;
use crate::git::bisect::Mark;
use crate::ui::button::{self, Size};

impl Tab {
    /// A commit picked from the graph's menu. With no bisect running, the first pick waits for
    /// one of the other kind, then the bisect starts; while one runs, it marks that commit.
    pub(super) fn bisect_pick(
        &mut self,
        id: String,
        mark: Mark,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.repo.as_ref().is_some_and(|s| s.bisect.is_some()) {
            self.doing(s::MARKING, "");
            self.run_write(
                window,
                cx,
                move |r| async move {
                    let r = &r;
                    {
                        r.bisect_mark(mark, Some(&id))
                            .await
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    }
                },
                |_, _, _| {},
            );
            return;
        }
        match self.bisect_first.take() {
            Some((other, m)) if m != mark && other != id => {
                let (bad, good) = if mark == Mark::Bad {
                    (id, other)
                } else {
                    (other, id)
                };
                self.doing(s::MARKING, "");
                self.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            r.bisect_start(&bad, &good)
                                .await
                                .map(|_| ())
                                .map_err(|e| e.to_string())
                        }
                    },
                    |_, _, _| {},
                );
            }
            _ => {
                self.op_notice = Some(
                    match mark {
                        Mark::Bad => s::BISECT_PICK_GOOD,
                        _ => s::BISECT_PICK_BAD,
                    }
                    .to_string(),
                );
                self.bisect_first = Some((id, mark));
                cx.notify();
            }
        }
    }

    /// Answers the step being tested.
    pub(super) fn bisect_step(&mut self, mark: Mark, window: &mut Window, cx: &mut Context<Self>) {
        if !self.repo.as_ref().is_some_and(|s| s.bisect.is_some()) || !self.can_act() {
            return;
        }
        self.doing(s::MARKING, "");
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                {
                    r.bisect_mark(mark, None)
                        .await
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                }
            },
            |_, _, _| {},
        );
    }

    /// Asks for a test command and lets git run every remaining step with it.
    pub(super) fn bisect_run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.repo.as_ref().is_some_and(|s| s.bisect.is_some()) {
            return;
        }
        self.prompt(
            window,
            cx,
            s::BISECT_RUN_TITLE.get(),
            vec![(s::BISECT_RUN_FIELD.get(), String::new())],
            s::BISECT_RUN.get(),
            |this, v, w, cx| {
                let Some(argv) = crate::git::ops::command_words(&v[0]) else {
                    this.op_error = Some(s::BISECT_BAD_COMMAND.to_string());
                    cx.notify();
                    return;
                };
                this.run_long(s::BISECT_RUNNING, w, cx, move |r, _| async move {
                    let r = &r;
                    r.bisect_run(&argv).await.map(|_| ())
                });
            },
        );
    }

    /// Ends the bisect after a confirmation, back on the branch it started from.
    pub(super) fn bisect_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.bisect_first = None;
        if !self.repo.as_ref().is_some_and(|s| s.bisect.is_some()) {
            return;
        }
        self.confirm(
            window,
            cx,
            s::BISECT_STOP_TITLE.get(),
            s::BISECT_STOP_BODY.to_string(),
            s::BISECT_STOP.get(),
            |this, w, cx| {
                this.doing(s::ENDING_SEARCH, "");
                this.run_write(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.bisect_reset().await.map_err(|e| e.to_string())
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    /// The bisect banner: what is left and the step's answers; the found commit at the end.
    pub(super) fn render_bisect_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.repo.as_ref()?;
        let b = state.bisect.as_ref()?;
        let abbrev = self.abbrev();
        let name = |id: &str| {
            let subject = state
                .commits
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.subject.clone())
                .unwrap_or_default();
            format!("{} {subject}", crate::git::oid::short(id, abbrev))
        };
        let busy = self.busy || self.progress.is_some();
        let text = match (&b.found, &b.current) {
            (Some(f), _) => s::bisect_found(&name(f)),
            (None, Some(c)) => s::bisect_status(b.remaining, b.steps, &name(c)),
            (None, None) => s::bisect_status(b.remaining, b.steps, "…"),
        };
        let found = b.found.clone();
        let step = |id: &'static str, label: &'static str, mark: Mark, cx: &mut Context<Self>| {
            button::secondary(id, Size::Small)
                .label(label)
                .disabled(busy)
                .on_click(cx.listener(move |t, _, w, cx| t.bisect_step(mark, w, cx)))
        };
        let mut bar = crate::ui::pattern::banner(crate::ui::pattern::Tone::Info, cx)
            .child(clip("bisect-status", text).flex_1());
        match found {
            Some(id) => {
                bar = bar.child(
                    button::secondary("bisect-show", Size::Small)
                        .label(s::SHOW_IN_GRAPH)
                        .on_click(
                            cx.listener(move |t, _, _, cx| t.jump_to_commit(id.clone(), true, cx)),
                        ),
                );
            }
            None => {
                bar = bar
                    .child(step("bisect-good", s::BISECT_GOOD.get(), Mark::Good, cx))
                    .child(step("bisect-bad", s::BISECT_BAD.get(), Mark::Bad, cx))
                    .child(step("bisect-skip", s::BISECT_SKIP.get(), Mark::Skip, cx))
                    .child(
                        button::secondary("bisect-run", Size::Small)
                            .label(s::BISECT_RUN)
                            .disabled(busy)
                            .on_click(cx.listener(|t, _, w, cx| t.bisect_run(w, cx))),
                    );
            }
        }
        Some(
            bar.child(
                button::secondary("bisect-stop", Size::Small)
                    .label(s::BISECT_STOP)
                    .disabled(busy)
                    .on_click(cx.listener(|t, _, w, cx| t.bisect_stop(w, cx))),
            )
            .into_any_element(),
        )
    }

    /// The tint of graph row `id` while bisecting: the commit being tested, the found one, and
    /// the ends already marked.
    pub(super) fn bisect_tint(&self, id: &str, cx: &App) -> Option<Hsla> {
        let b = self.repo.as_ref()?.bisect.as_ref()?;
        let theme = cx.theme();
        if b.current.as_deref() == Some(id) || b.found.as_deref() == Some(id) {
            Some(theme.primary.opacity(0.22))
        } else if b.bad.as_deref() == Some(id) {
            Some(theme.danger.opacity(0.14))
        } else if b.good.iter().any(|g| g == id) {
            Some(theme.success.opacity(0.14))
        } else if b.found.is_none() && b.range.contains(id) {
            // Still possible: the range left between good and bad, shaded faintly.
            Some(theme.warning.opacity(0.08))
        } else {
            None
        }
    }
}
