//! Settings' rows for AI through a hosted service (`ai::hosted`), and the dialog that takes its
//! key. The key goes from the field to the service's check and the system's store; the field is
//! emptied the moment Save is pressed, and a saved key is never shown again.

use std::cell::RefCell;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;

use super::*;
use crate::ai::hosted::{Hosted, Service, anthropic, key};
use crate::ai::{AiError, Profile};
use crate::secret::Secret;
use crate::ui::button::{self, Size};
use crate::ui::icons;

/// What the dialog says under its field.
#[derive(Clone, Default)]
struct Saving {
    busy: bool,
    error: Option<String>,
}

type State = Rc<RefCell<Saving>>;

impl Tab {
    /// The row that sets the service up, or changes and removes its key and picks its model.
    pub(super) fn render_ai_key(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let service = &anthropic::SERVICE;
        let mut profile = self.settings.ai.profiles.iter();
        let profile = profile.rfind(|p| p.provider == service.kind);
        let open = cx.listener(|this, _, w, cx| this.open_ai_key(w, cx));
        let label = match profile {
            Some(_) => s::AK_CHANGE,
            None => s::AK_SET_UP,
        };
        let set = button::secondary("set-ai-key", Size::Small)
            .label(label)
            .on_click(open);
        let remove = profile.map(|_| {
            let go = cx.listener(|this, _, w, cx| this.remove_ai_key(w, cx));
            pointer(
                button::ghost("set-ai-key-remove", Size::Small)
                    .label(s::AK_REMOVE)
                    .on_click(go),
                true,
            )
        });
        let buttons = div().flex().gap_2().child(pointer(set, true));
        let hint = Some(s::AK_HINT.into());
        let control = buttons.children(remove).into_any_element();
        let mut rows = vec![
            setting_row(Item::AiMore, s::AK_ROW.get(), hint, control, &theme).into_any_element(),
        ];
        if let Some(p) = profile {
            let hint = Some(s::AK_MODEL_HINT.into());
            let pick = select("set-ai-model", models(service, p));
            rows.push(
                setting_row(Item::AiMore, s::AK_MODEL.get(), hint, pick, &theme).into_any_element(),
            );
        }
        rows
    }

    pub(in crate::ui::tab) fn open_ai_key(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(w, cx).masked(true));
        self.ai_key_input = Some(input.clone());
        let state = State::default();
        let weak = cx.entity().downgrade();
        let first = input.clone();
        w.open_alert_dialog(cx, move |alert, _, cx| {
            let theme = cx.theme().clone();
            let now = state.borrow().clone();
            let (weak, state, field) = (weak.clone(), state.clone(), input.clone());
            let stop = state.clone();
            let page = button::secondary("ai-key-page", Size::Regular)
                .label(s::AK_GET)
                .icon(icons::OPEN_LINK)
                .on_click(|_, _, cx| cx.open_url(anthropic::SERVICE.key_page));
            let line = |t: String, c| div().text_sm().text_color(c).child(t);
            alert
                .title(s::AK_TITLE)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .w_full()
                        .child(div().text_sm().child(s::AK_BODY))
                        .child(div().flex().child(page))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(div().text_xs().child(s::AK_KEY))
                                .child(Input::new(&input).cleanable(true)),
                        )
                        .children(now.error.map(|e| line(e, theme.danger))),
                )
                .confirm()
                .ok_text(s::AK_SAVE)
                .ok_variant(ButtonVariant::Primary)
                .cancel_text(s::CANCEL)
                .on_cancel(move |_, _, _| {
                    stop.borrow_mut().busy = false;
                    true
                })
                .on_ok(move |_, w, cx| {
                    let typed = field.read(cx).value().to_string();
                    field.update(cx, |i, cx| i.set_value("", w, cx));
                    let _ = weak.update(cx, |this, cx| {
                        this.save_ai_key(Secret::trimmed(typed), state.clone(), w, cx)
                    });
                    // It closes when the service has taken the key.
                    false
                })
        });
        first.update(cx, |i, cx| i.focus(w, cx));
    }

    /// Tries the key, keeps it, and makes the service the default.
    fn save_ai_key(&mut self, key: Secret, state: State, w: &mut Window, cx: &mut Context<Self>) {
        if state.borrow().busy {
            return;
        }
        if key.is_empty() {
            state.borrow_mut().error = Some(s::AK_EMPTY.into());
            return w.refresh();
        }
        *state.borrow_mut() = Saving {
            busy: true,
            error: None,
        };
        w.refresh();
        let service: &'static Service = &anthropic::SERVICE;
        let hosted = Hosted::new(service, Profile::default(), key.clone(), self.log.clone());
        self.doing(s::CHECKING_KEY, "");
        let shown = self.activity_begin(None, cx);
        cx.spawn_in(w, async move |this, cx| {
            let kept = async {
                hosted.check_key().await?;
                // Cancelled while it was tried: nothing is kept.
                if !state.borrow().busy {
                    return Ok::<_, AiError>(None);
                }
                Ok(Some(key::save(service, key).await))
            }
            .await;
            let _ = this.update_in(cx, |this, w, cx| {
                state.borrow_mut().busy = false;
                match kept {
                    Ok(Some(_)) => this.activity_over(shown, cx),
                    _ => this.activity_dropped(),
                }
                match kept {
                    Err(e) => state.borrow_mut().error = Some(crate::ui::tab::ai::error_words(&e)),
                    Ok(None) => {}
                    Ok(Some(kept)) => {
                        app_state::update_settings(cx, |s| s.ai.add_service(service, None));
                        this.op_notice = Some(match kept {
                            key::Kept::System => s::AK_KEPT.into(),
                            key::Kept::Session => s::AK_KEPT_SESSION.into(),
                        });
                        this.ai_key_input = None;
                        w.close_dialog(cx);
                        this.read_ai_status(cx);
                    }
                }
                w.refresh();
                cx.notify();
            });
        })
        .detach();
    }

    fn remove_ai_key(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.confirm(
            w,
            cx,
            s::AK_REMOVE_TITLE.get(),
            s::AK_REMOVE_BODY.into(),
            s::AK_REMOVE.get(),
            |this, w, cx| {
                this.doing(s::REMOVING_KEY, "");
                let shown = this.activity_begin(None, cx);
                cx.spawn_in(w, async move |this, cx| {
                    let gone = key::forget(&anthropic::SERVICE).await;
                    let _ = this.update_in(cx, |this, _, cx| {
                        if gone.is_ok() {
                            this.activity_over(shown, cx);
                            app_state::update_settings(cx, |s| {
                                s.ai.remove_service(&anthropic::SERVICE)
                            });
                            this.op_notice = Some(s::AK_REMOVED.into());
                            this.read_ai_status(cx);
                        } else {
                            this.activity_dropped();
                            this.op_error = Some(s::AK_NOT_REMOVED.into());
                        }
                        cx.notify();
                    });
                })
                .detach();
            },
        );
    }
}

fn models(service: &'static Service, profile: &Profile) -> Vec<Choice> {
    let current = profile.model.as_deref().unwrap_or(service.models[0].id);
    let choice = |id: &str, name: String| -> Choice {
        let (profile, model) = (profile.id.clone(), id.to_string());
        let pick = move |cx: &mut App| {
            let (profile, model) = (profile.clone(), model.clone());
            app_state::update_settings(cx, move |s| {
                if let Some(p) = s.ai.profiles.iter_mut().find(|p| p.id == profile) {
                    p.model = Some(model);
                }
            })
        };
        (name.into(), id == current, Rc::new(pick))
    };
    let mut all: Vec<Choice> = service
        .models
        .iter()
        .map(|m| choice(m.id, m.name.into()))
        .collect();
    // One named in the settings file by hand stays chosen and shown.
    if !service.models.iter().any(|m| m.id == current) {
        all.push(choice(current, current.into()));
    }
    all
}
