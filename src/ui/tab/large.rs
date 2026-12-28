//! Large repositories (N3c): choosing the folders to check out (sparse checkout, cone mode) and
//! the settings that make git faster on many files. Every change is confirmed and runs through
//! the user's git (`git::large`).

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::input::{Textarea, TextareaState};

use super::branches::error_text;
use super::*;
use crate::git::large::{self, Tune};
use crate::ui::button::{self, Size};
use crate::ui::zoom::px;

/// Plain words for a suggested setting.
fn tune_words(t: &Tune) -> (&'static str, &'static str) {
    match t.key {
        "core.fsmonitor" => (s::TUNE_MONITOR.get(), s::TUNE_MONITOR_WHY.get()),
        _ => (s::TUNE_MANY_FILES.get(), s::TUNE_MANY_FILES_WHY.get()),
    }
}

impl Tab {
    /// "Choose folders to check out": the folders now checked out (or every top folder as a
    /// hint), one per line; Check out these (confirmed) or Check out everything.
    pub(super) fn open_sparse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let read =
                async move { Ok::<_, GitError>((repo.sparse().await?, repo.top_folders().await?)) }
                    .await;
            let _ = this.update_in(cx, |this, w, cx| match read {
                Ok((sp, tops)) => this.sparse_dialog(sp, tops, w, cx),
                Err(e) => {
                    this.op_error = Some(error_text(&e));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn sparse_dialog(
        &mut self,
        sp: large::Sparse,
        tops: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(4, 14)
                .placeholder(s::SPARSE_PLACEHOLDER)
        });
        if sp.enabled {
            let text = sp.dirs.join("\n");
            input.update(cx, |i, cx| i.set_value(text, window, cx));
        }
        let hint = if tops.is_empty() {
            String::new()
        } else {
            crate::msg!("sparse-tops-list", list = tops.join(", "))
        };
        let state = if sp.enabled {
            s::SPARSE_ON
        } else {
            s::SPARSE_OFF
        };
        let weak = cx.entity().downgrade();
        let field = input.clone();
        let enabled = sp.enabled;
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let (wset, woff, typed) = (weak.clone(), weak.clone(), input.clone());
            let mut footer = crate::ui::pattern::dialog_footer().child(
                button::secondary("sparse-cancel", Size::Regular)
                    .label(s::CANCEL)
                    .on_click(|_, w, cx| w.close_dialog(cx)),
            );
            if enabled {
                footer = footer.child(
                    button::secondary("sparse-all", Size::Regular)
                        .label(s::SPARSE_ALL)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = woff.update(cx, |t, cx| t.sparse_apply(None, w, cx));
                        }),
                );
            }
            footer = footer.child(
                button::primary("sparse-set", Size::Regular)
                    .label(s::SPARSE_SET)
                    .on_click(move |_, w, cx| {
                        let text = typed.read(cx).value().to_string();
                        w.close_dialog(cx);
                        let _ = wset.update(cx, |t, cx| t.sparse_apply(Some(text), w, cx));
                    }),
            );
            dialog
                .title(s::SPARSE_TITLE)
                .w(px(520.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .text_sm()
                        .child(state)
                        .child(div().w_full().child(Textarea::new(&input)))
                        .when(!hint.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(hint.clone()),
                            )
                        }),
                )
                .footer(footer)
        });
        field.update(cx, |i, cx| i.focus(window, cx));
    }

    /// Confirms, then sets the folders (`Some`) or checks every file out again (`None`).
    fn sparse_apply(&mut self, text: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let dirs = match text.as_deref().map(large::parse_dirs) {
            Some(Err(bad)) => {
                self.op_error = Some(crate::msg!("sparse-bad-bad", bad));
                cx.notify();
                return;
            }
            Some(Ok(d)) if d.is_empty() => {
                self.op_error = Some(s::SPARSE_NONE.into());
                cx.notify();
                return;
            }
            Some(Ok(d)) => Some(d),
            None => None,
        };
        let desc = match &dirs {
            Some(d) => format!("{}\n\n{}", s::SPARSE_CONFIRM, d.join("\n")),
            None => s::SPARSE_ALL_CONFIRM.to_string(),
        };
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::SPARSE_TITLE.get(), s::SPARSE_GO.get()),
            desc,
            move |this, w, cx| {
                let dirs = dirs.clone();
                this.doing(s::CHOOSING_FOLDERS, "");
                this.run_write(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            match &dirs {
                                Some(d) => r.sparse_set(d).await,
                                None => r.sparse_disable().await,
                            }
                            .map_err(|e| error_text(&e))
                        }
                    },
                    |this, _, cx| {
                        this.op_notice = Some(s::SPARSE_DONE.into());
                        cx.notify();
                    },
                );
            },
        );
    }

    /// Reads the suggestions for a large repository in the background; when there are any, one
    /// quiet line says so (asked at the moment of need, once per repository opened).
    pub(super) fn check_large(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let tunes = async move { repo.tunes().await.unwrap_or_default() }.await;
            if !tunes.is_empty() {
                let _ = this.update(cx, |this, cx| {
                    if this.op_notice.is_none() {
                        this.op_notice = Some(s::TUNE_NOTICE.into());
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// "Make git faster here": each suggested setting with why, each turned on after a
    /// confirmation through `git config --local`.
    pub(super) fn open_tunes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let read = async move { repo.tunes().await }.await;
            let _ = this.update_in(cx, |this, w, cx| match read {
                Ok(t) => this.tunes_dialog(t, w, cx),
                Err(e) => {
                    this.op_error = Some(error_text(&e));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn tunes_dialog(&mut self, tunes: Vec<Tune>, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let mut body = div().flex().flex_col().gap_2().text_sm();
            if tunes.is_empty() {
                body = body.child(s::TUNE_NONE);
            }
            for (i, t) in tunes.iter().enumerate() {
                let (name, why) = tune_words(t);
                let (key, value) = (t.key, t.value);
                let weak = weak.clone();
                body = body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(why),
                                ),
                        )
                        .child(
                            button::secondary(("tune-on", i), Size::Small)
                                .label(s::TUNE_ON)
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    let _ = weak
                                        .update(cx, |t, cx| t.apply_tune(key, value, name, w, cx));
                                }),
                        ),
                );
            }
            dialog.title(s::TUNE_TITLE).w(px(520.)).child(body).footer(
                crate::ui::pattern::dialog_footer().child(
                    button::primary("tune-close", Size::Regular)
                        .label(s::CLOSE)
                        .on_click(|_, w, cx| w.close_dialog(cx)),
                ),
            )
        });
    }

    fn apply_tune(
        &mut self,
        key: &'static str,
        value: &'static str,
        name: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::TUNE_TITLE.get(), s::TUNE_ON.get()),
            format!("{name}\n\n{} {key} = {value}", s::TUNE_CONFIRM),
            move |this, w, cx| {
                this.doing(s::SAVING_SETTING, "");
                this.run_write(
                    w,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.set_tune(key, value).await.map_err(|e| error_text(&e))
                    },
                    |this, _, cx| {
                        this.op_notice = Some(s::TUNE_DONE.into());
                        cx.notify();
                    },
                );
            },
        );
    }
}
