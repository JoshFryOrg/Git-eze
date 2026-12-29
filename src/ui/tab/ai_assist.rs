//! The AI row inside a dialog or a pane (plan `ai-assist`, the A6-A8 GUI): one button, then
//! (the first time, or when something was held back as a secret) an inline "Send to Claude?"
//! preview with "Show full text", then "Asking Claude…" with Cancel, then the answer handed
//! to the caller, which only fills fields. The dialog's own OK button does any write, so the
//! app writes only after the user accepts.
//!
//! The row is drawn only when the caller found AI available (D8); it holds no task logic:
//! `gather` reads the repository (through `ai::context`'s privacy filter) and `parse` is the
//! task's own pure parser, both run off the UI thread.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::input::{Input, InputState};

use super::*;
use crate::ai::context::Prepared;
use crate::ai::{self, AiError, Provider as _};
use crate::git::repo::Repo;
use crate::git::runner::Progress;
use crate::ui::zoom::px;

type Continue = Box<dyn FnOnce(&mut Tab, &mut Window, &mut Context<Tab>)>;
type Start = Rc<dyn Fn(&mut Tab, Assist, &mut Window, &mut Context<Tab>)>;

/// What a request sends, for the preview: files through the privacy filter, or a short
/// description of what goes (commit subjects, a branch description).
pub(super) enum Sends {
    Files(Prepared),
    Only(&'static str),
}

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Reading,
    Preview {
        /// Who it goes to.
        kind: ai::ProviderKind,
        text: String,
        full: String,
        show_full: bool,
    },
    Running(Progress),
    Failed(String),
}

struct State {
    phase: Phase,
    send: Option<Continue>,
    start: Start,
}

/// One AI row's state, shared between the dialog's builder (redrawn on every frame) and the
/// background task.
#[derive(Clone)]
pub(super) struct Assist(Rc<RefCell<State>>);

/// The preview's text for a request: the one-time `notice` when it is due, then what goes.
pub(super) fn sends_text(sends: &Sends, notice: Option<String>) -> String {
    match sends {
        Sends::Files(p) => super::ai::preview_text(p, notice),
        Sends::Only(what) => {
            let notice = notice.map(|n| n + "\n\n").unwrap_or_default();
            crate::msg!("ai-will-send-notice-what", notice, what)
        }
    }
}

impl Assist {
    /// A row whose button runs `start` (which calls [`Tab::assist_run`]).
    pub(super) fn new(
        start: impl Fn(&mut Tab, Assist, &mut Window, &mut Context<Tab>) + 'static,
    ) -> Self {
        Self(Rc::new(RefCell::new(State {
            phase: Phase::Idle,
            send: None,
            start: Rc::new(start),
        })))
    }

    fn set(&self, phase: Phase) {
        let mut st = self.0.borrow_mut();
        st.phase = phase;
        if !matches!(st.phase, Phase::Preview { .. }) {
            st.send = None;
        }
    }

    /// Whether a request is being read or sent (the caller may disable its OK button).
    pub(super) fn working(&self) -> bool {
        matches!(
            self.0.borrow().phase,
            Phase::Reading | Phase::Running(_) | Phase::Preview { .. }
        )
    }

    /// Stops a running request (the dialog was closed).
    pub(super) fn cancel(&self) {
        if let Phase::Running(p) = &self.0.borrow().phase {
            p.cancel();
        }
    }

    /// The row: `label` on the button, `tip` as its tooltip. `id` keeps element ids unique
    /// when one screen shows two rows.
    pub(super) fn render(
        &self,
        id: &'static str,
        label: &'static str,
        tip: &'static str,
        weak: WeakEntity<Tab>,
        theme: &gpui_kit::component::Theme,
    ) -> AnyElement {
        let small = crate::ui::button::Size::Small;
        let st = self.0.borrow();
        let row = div().flex().flex_col().gap_1().w_full();
        let start_button = |label: &'static str| {
            let (me, weak) = (self.clone(), weak.clone());
            crate::ui::button::ghost(SharedString::from(format!("{id}-start")), small)
                .label(label)
                .icon(crate::ui::icons::AI)
                .tooltip(tip)
                .on_click(move |_, window, cx| {
                    let start = me.0.borrow().start.clone();
                    let me = me.clone();
                    let _ = weak.update(cx, |ws, cx| start(ws, me, window, cx));
                })
        };
        match &st.phase {
            Phase::Idle => row.child(div().flex().child(start_button(label))),
            Phase::Failed(e) => row.child(div().flex().child(start_button(label))).child(
                div()
                    .text_xs()
                    .text_color(theme.danger)
                    .child(SharedString::from(e.clone())),
            ),
            Phase::Reading => row.child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(s::AI_READING),
            ),
            Phase::Running(_) => {
                let me = self.clone();
                row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(s::AI_SUGGESTING),
                        )
                        .child(
                            crate::ui::button::secondary(
                                SharedString::from(format!("{id}-cancel")),
                                small,
                            )
                            .label(s::CANCEL)
                            .on_click(move |_, window, _| {
                                me.cancel();
                                window.refresh();
                            }),
                        ),
                )
            }
            Phase::Preview {
                kind,
                text,
                full,
                show_full,
            } => {
                let (toggle, send, skip) = (self.clone(), self.clone(), self.clone());
                let weak = weak.clone();
                let show_full = *show_full;
                row.p_2()
                    .gap_2()
                    .border_1()
                    .border_color(theme.border)
                    .radius_box()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(s::ai_preview_title(*kind)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(SharedString::from(text.clone())),
                    )
                    .child(full_text_toggle(
                        SharedString::from(format!("{id}-full")),
                        show_full,
                        move |window| {
                            if let Phase::Preview { show_full, .. } =
                                &mut toggle.0.borrow_mut().phase
                            {
                                *show_full = !*show_full;
                            }
                            window.refresh();
                        },
                    ))
                    .when(show_full, |d| {
                        d.child(full_text_box(
                            SharedString::from(format!("{id}-full-text")),
                            full.clone(),
                            theme,
                        ))
                    })
                    .child(
                        crate::ui::pattern::dialog_footer()
                            .child(
                                crate::ui::button::secondary(
                                    SharedString::from(format!("{id}-skip")),
                                    small,
                                )
                                .label(s::AI_NOT_NOW)
                                .on_click(move |_, window, _| {
                                    skip.set(Phase::Idle);
                                    window.refresh();
                                }),
                            )
                            .child(
                                crate::ui::button::primary(
                                    SharedString::from(format!("{id}-send")),
                                    small,
                                )
                                .label(s::AI_SEND)
                                .on_click(move |_, window, cx| {
                                    let next = send.0.borrow_mut().send.take();
                                    if let Some(next) = next {
                                        let _ = weak.update(cx, |ws, cx| next(ws, window, cx));
                                    }
                                }),
                            ),
                    )
            }
        }
        .into_any_element()
    }
}

/// "Show full text" / "Hide full text": the exact text a request sends, behind a disclosure.
pub(super) fn full_text_toggle(
    id: SharedString,
    open: bool,
    on_click: impl Fn(&mut Window) + 'static,
) -> impl IntoElement {
    div().flex().child(
        crate::ui::button::ghost(id, crate::ui::button::Size::Small)
            .label(if open {
                s::AI_HIDE_FULL
            } else {
                s::AI_SHOW_FULL
            })
            .icon(if open {
                crate::ui::icons::DISCLOSURE_OPEN
            } else {
                crate::ui::icons::DISCLOSURE_CLOSED
            })
            .on_click(move |_, window, _| on_click(window)),
    )
}

/// The full request text: monospace, selectable height, scrolling.
pub(super) fn full_text_box(
    id: SharedString,
    text: String,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement {
    div()
        .id(id)
        .max_h(rems(16.))
        .overflow_y_scroll()
        .p_2()
        .border_1()
        .border_color(theme.border)
        .radius_box()
        .bg(theme.muted)
        .font_family(theme.mono_font_family.clone())
        .text_xs()
        .child(SharedString::from(text))
}

/// A one-field dialog's AI row: the row's words, and optional choices (suggested names) that
/// fill the field when clicked.
pub(super) struct AiField {
    pub id: &'static str,
    pub label: &'static str,
    pub tip: &'static str,
    pub assist: Assist,
    pub choices: Option<Rc<RefCell<Vec<String>>>>,
}

impl Tab {
    /// "Send to Claude?" as a dialog (the commit box, which has no dialog of its own): what
    /// goes and what is held back, and "Show full text" with the exact text sent.
    pub(super) fn ai_preview_dialog(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        kind: ai::ProviderKind,
        (text, full): (String, String),
        on_send: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let weak = cx.entity().downgrade();
        let on_send = Rc::new(on_send);
        let open = Rc::new(std::cell::Cell::new(false));
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let theme = cx.theme().clone();
            let (weak, on_send, o2) = (weak.clone(), on_send.clone(), open.clone());
            let shown = open.get();
            alert
                .title(s::ai_preview_title(kind))
                .width(px(560.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .w_full()
                        .child(div().text_sm().child(SharedString::from(text.clone())))
                        .child(full_text_toggle(
                            "ai-preview-full".into(),
                            shown,
                            move |w| {
                                o2.set(!o2.get());
                                w.refresh();
                            },
                        ))
                        .when(shown, |d| {
                            d.child(full_text_box(
                                "ai-preview-full-text".into(),
                                full.clone(),
                                &theme,
                            ))
                        }),
                )
                .confirm()
                .ok_text(s::AI_SEND)
                .ok_variant(ButtonVariant::Primary)
                .cancel_text(s::CANCEL)
                .on_ok(move |_, window, cx| {
                    let on_send = on_send.clone();
                    let _ = weak.update(cx, |this, cx| on_send(this, window, cx));
                    true
                })
        });
    }
}

impl Tab {
    /// A dialog with one text field and an AI row under it (the create-branch and stash
    /// dialogs when AI is available). `on_ok` gets the trimmed text and does the write.
    pub(super) fn field_dialog(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        (title, label, ok): (&'static str, &'static str, &'static str),
        input: Entity<InputState>,
        ai: AiField,
        on_ok: impl Fn(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let weak = cx.entity().downgrade();
        let on_ok = Rc::new(on_ok);
        let first = input.clone();
        let ai = Rc::new(ai);
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let theme = cx.theme().clone();
            let (weak, input, on_ok) = (weak.clone(), input.clone(), on_ok.clone());
            let (a1, a2) = (ai.assist.clone(), ai.assist.clone());
            let list = ai
                .choices
                .as_ref()
                .map(|c| c.borrow().clone())
                .unwrap_or_default();
            let chips: Vec<AnyElement> = list
                .into_iter()
                .enumerate()
                .map(|(i, n)| {
                    let input = input.clone();
                    crate::ui::button::secondary(
                        (SharedString::from(format!("{}-choice", ai.id)), i),
                        crate::ui::button::Size::Small,
                    )
                    .label(SharedString::from(n.clone()))
                    .on_click(move |_, window, cx| {
                        input.update(cx, |i, cx| i.set_value(n.clone(), window, cx));
                    })
                    .into_any_element()
                })
                .collect();
            alert
                .title(title)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .w_full()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(div().text_xs().child(label))
                                .child(Input::new(&input).cleanable(true)),
                        )
                        .child(
                            ai.assist
                                .render(ai.id, ai.label, ai.tip, weak.clone(), &theme),
                        )
                        .when(!chips.is_empty(), |d| {
                            d.child(div().flex().flex_wrap().gap_1().children(chips))
                        }),
                )
                .confirm()
                .ok_text(ok)
                .ok_variant(ButtonVariant::Primary)
                .cancel_text(s::CANCEL)
                .on_cancel(move |_, _, _| {
                    a1.cancel();
                    true
                })
                .on_ok(move |_, window, cx| {
                    a2.cancel();
                    let text = input.read(cx).value().trim().to_string();
                    let on_ok = on_ok.clone();
                    let _ = weak.update(cx, |this, cx| on_ok(this, text, window, cx));
                    true
                })
        });
        first.update(cx, |i, cx| i.focus(window, cx));
    }
}

impl Tab {
    /// Reads, previews (when needed) and sends one request for `assist`'s row. `gather` builds
    /// the request and what it sends from the repository, off the UI thread; `parse` reads
    /// the answer (also off it); `accept` gets the answer on the UI thread and only fills
    /// fields. The cost is passed only for API-key sign-ins (D6).
    pub(super) fn assist_run<C: 'static, A: 'static, GF, PF>(
        &mut self,
        assist: Assist,
        window: &mut Window,
        cx: &mut Context<Self>,
        gather: impl FnOnce(Repo) -> GF + 'static,
        parse: impl FnOnce(serde_json::Value, C) -> PF + 'static,
        accept: impl FnOnce(&mut Self, A, Option<f64>, &mut Window, &mut Context<Self>) + 'static,
    ) where
        GF: std::future::Future<Output = Result<(ai::Request, Sends, C), String>> + 'static,
        PF: std::future::Future<Output = Result<A, AiError>> + 'static,
    {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if assist.working() {
            return;
        }
        let repo = state.repo.clone();
        let settings = crate::ui::app_state::settings(cx).clone();
        let log = self.log.clone();
        assist.set(Phase::Reading);
        window.refresh();
        cx.spawn_in(window, async move |this, cx| {
            let read = async move {
                let (req, sends, c) = gather(repo.clone()).await?;
                let ready = ai::ready(&settings, Some(&repo.root), &log)
                    .await
                    .map_err(|e| super::ai::error_words(&e))?;
                let prefs = settings.repo(&repo.root).ai;
                let first = !settings.ai.seen(ready.provider.kind()) || !prefs.preview_seen;
                Ok::<_, String>((req, sends, c, ready, first, repo.root.clone()))
            }
            .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let (req, sends, c, ready, first, root) = match read {
                    Ok(r) => r,
                    Err(e) => {
                        assist.set(Phase::Failed(e));
                        window.refresh();
                        return;
                    }
                };
                let secret = matches!(&sends, Sends::Files(p) if p.has_secret());
                if first || secret {
                    let kind = ready.provider.kind();
                    let notice = first.then(|| s::ai_notice(s::AI_NOTICE_ANY, kind));
                    let text = sends_text(&sends, notice);
                    let full = req.input.clone();
                    let a2 = assist.clone();
                    let next: Continue = Box::new(move |this, window, cx| {
                        crate::ui::app_state::update_settings(cx, |st| {
                            st.ai.mark_seen(kind);
                            st.update_repo(&root, |p| p.ai.preview_seen = true);
                        });
                        this.assist_send(a2, (req, ready, c), parse, accept, window, cx);
                    });
                    assist.set(Phase::Preview {
                        kind,
                        text,
                        full,
                        show_full: false,
                    });
                    assist.0.borrow_mut().send = Some(next);
                    window.refresh();
                } else {
                    this.assist_send(assist.clone(), (req, ready, c), parse, accept, window, cx);
                }
            });
        })
        .detach();
    }

    fn assist_send<C: 'static, A: 'static, PF>(
        &mut self,
        assist: Assist,
        (req, ready, c): (ai::Request, ai::Ready, C),
        parse: impl FnOnce(serde_json::Value, C) -> PF + 'static,
        accept: impl FnOnce(&mut Self, A, Option<f64>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) where
        PF: std::future::Future<Output = Result<A, AiError>> + 'static,
    {
        let progress = Progress::default();
        assist.set(Phase::Running(progress.clone()));
        window.refresh();
        let by_key = ready.sign_in.bills_by_key();
        cx.spawn_in(window, async move |this, cx| {
            let r = async move {
                let out = ready
                    .provider
                    .run(&req, &mut |_| {}, &progress)
                    .await
                    .map_err(|e| super::ai::error_words(&e))?;
                let cost = out.cost_usd.filter(|_| by_key);
                let a = parse(out.json, c)
                    .await
                    .map_err(|e| super::ai::error_words(&e))?;
                Ok::<_, String>((a, cost))
            }
            .await;
            let _ = this.update_in(cx, |this, window, cx| {
                match r {
                    Ok((a, cost)) => {
                        assist.set(Phase::Idle);
                        accept(this, a, cost, window, cx);
                    }
                    Err(e) => assist.set(Phase::Failed(e)),
                }
                window.refresh();
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Sends, sends_text};
    use crate::ui::strings as s;

    #[test]
    fn a_description_only_request_says_what_goes() {
        let t = sends_text(
            &Sends::Only("commit subjects"),
            Some(s::AI_NOTICE_ANY.into()),
        );
        assert!(t.starts_with(s::AI_NOTICE_ANY.get()));
        assert!(t.ends_with("commit subjects"));
        let t = sends_text(&Sends::Only("commit subjects"), None);
        assert!(!t.contains(s::AI_NOTICE_ANY.get()));
    }
}
