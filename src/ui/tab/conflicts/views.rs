//! The conflict editor's views: the text conflict, its details and special cases.

use super::*;

impl Tab {
    pub(in crate::ui::tab) fn render_text_conflict(
        &self,
        doc: Doc,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use crate::ui::button::{self, Size};
        let theme = cx.theme().clone();
        let ed = self.conflict.as_ref().expect("open");
        let n = doc.conflicts();
        let left = match n {
            0 => s::NO_CONFLICTS_LEFT.to_string(),
            1 => s::CONFLICTS_LEFT_ONE.to_string(),
            n => format!("{n} {}", s::CONFLICTS_LEFT_MANY),
        };
        let keep = choice_label(s::TAKE_OURS, ed.ours_short.as_deref());
        let take = choice_label(s::TAKE_THEIRS, ed.theirs_short.as_deref());
        // One card per conflict: the two versions, then the three choices. Invisible and
        // unusual characters are boxed line by line (N2k) when the setting is on.
        let show_unusual = self.settings.show_unusual_chars;
        let side = |id: (&'static str, usize), title: String, text: String| {
            let lines = text.split('\n').enumerate().map(|(i, l)| {
                crate::ui::unusual::line(
                    format!("{}-{}-u{i}", id.0, id.1),
                    SharedString::from(l.to_string()),
                    Vec::new(),
                    crate::ui::unusual::Show {
                        select: true,
                        ..show_unusual.into()
                    },
                    cx,
                )
            });
            let body = div().flex().flex_col().children(lines.collect::<Vec<_>>());
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    clip(id, title)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .p_2()
                        .radius_row()
                        .bg(theme.muted)
                        .text_xs()
                        .font_family(theme.mono_font_family.clone())
                        .overflow_hidden()
                        .child(body),
                )
        };
        let mut cards = div()
            .id("conflict-cards")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .overflow_y_scrollbar();
        if n == 0 {
            cards = cards.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(s::CONFLICTS_ALL_CHOSEN),
            );
        }
        for (ix, h) in doc.hunks().enumerate() {
            let choose = |id: &'static str, label: String, c: Choice| {
                crate::ui::toolbar::pointer(
                    button::secondary((id, ix), Size::Small)
                        .label(label)
                        .disabled(busy)
                        .on_click(cx.listener(move |t, _, w, cx| t.take_at(ix, c, w, cx))),
                    !busy,
                )
            };
            cards = cards.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .radius_box()
                    .border_1()
                    .border_color(if ix == ed.current {
                        theme.warning
                    } else {
                        theme.border
                    })
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!(
                                "{} {} {} {n}",
                                s::CONFLICT_WORD,
                                ix + 1,
                                s::CONFLICT_N_OF
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(side(
                                ("card-ours", ix),
                                ed.ours_name.clone(),
                                preview(&h.ours, 8),
                            ))
                            .child(side(
                                ("card-theirs", ix),
                                ed.theirs_name.clone(),
                                preview(&h.theirs, 8),
                            )),
                    )
                    .children(
                        if show_unusual {
                            crate::app::unusual::layout(&h.ours, &h.theirs)
                        } else {
                            Vec::new()
                        }
                        .into_iter()
                        .map(|l| {
                            div()
                                .text_xs()
                                .text_color(theme.warning)
                                .child(s::unusual_layout(l))
                        }),
                    )
                    .children(
                        ed.ai
                            .iter()
                            .find(|(raw, _)| raw == &h.raw)
                            .map(|(raw, sug)| {
                                let raw = raw.clone();
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(side(
                                        ("card-ai", ix),
                                        if sug.low {
                                            format!(
                                                "{} ({})",
                                                s::AI_SUGGESTED,
                                                s::AI_LOW_CONFIDENCE
                                            )
                                        } else {
                                            s::AI_SUGGESTED.to_string()
                                        },
                                        preview(sug.text.as_bytes(), 8),
                                    ))
                                    .when(!sug.explanation.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_xs()
                                                .text_color(if sug.low {
                                                    theme.warning
                                                } else {
                                                    theme.muted_foreground
                                                })
                                                .child(sug.explanation.clone()),
                                        )
                                    })
                                    .child(
                                        div().flex().child(crate::ui::toolbar::pointer(
                                            button::secondary(("card-ai-accept", ix), Size::Small)
                                                .label(s::AI_ACCEPT)
                                                .disabled(busy)
                                                .on_click(cx.listener(move |t, _, w, cx| {
                                                    t.ai_accept_hunk(&raw, w, cx)
                                                })),
                                            !busy,
                                        )),
                                    )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(choose("card-keep", keep.clone(), Choice::Ours))
                            .child(choose("card-take", take.clone(), Choice::Theirs))
                            .child(choose(
                                "card-both",
                                s::TAKE_BOTH_OURS_FIRST.to_string(),
                                Choice::OursThenTheirs,
                            )),
                    ),
            );
        }
        let path = ed.path.clone();
        let (p1, p2) = (path.clone(), path.clone());
        let status = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if n == 0 { theme.success } else { theme.warning })
                    .child(left),
            )
            .when(n > 0 && self.ai_available(cx), |d| {
                let has = doc
                    .hunks()
                    .any(|h| ed.ai.iter().any(|(raw, _)| raw == &h.raw));
                d.child(crate::ui::toolbar::pointer(
                    button::ghost("conflict-ai", Size::Small)
                        .label(s::AI_SUGGEST)
                        .tooltip(s::AI_SUGGEST_TIP)
                        .disabled(busy)
                        .on_click(cx.listener(|t, _, w, cx| t.ai_suggest_conflict(w, cx))),
                    !busy,
                ))
                .when(has, |d| {
                    d.child(crate::ui::toolbar::pointer(
                        button::secondary("conflict-ai-all", Size::Small)
                            .label(s::AI_RESOLVE_ALL)
                            .disabled(busy)
                            .on_click(cx.listener(|t, _, w, cx| t.ai_resolve_all(w, cx))),
                        !busy,
                    ))
                })
            })
            .child(
                button::ghost("conflict-details", Size::Small)
                    .label(s::SI_DETAILS)
                    .icon(if ed.details {
                        crate::ui::icons::DISCLOSURE_OPEN
                    } else {
                        crate::ui::icons::DISCLOSURE_CLOSED
                    })
                    .on_click(cx.listener(|t, _, _, cx| {
                        if let Some(e) = t.conflict.as_mut() {
                            e.details = !e.details;
                        }
                        cx.notify();
                    })),
            );
        let footer = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(theme.border)
            .child(crate::ui::toolbar::pointer(
                button::primary("save-resolved", Size::Small)
                    .label(s::SAVE_RESOLVED)
                    .disabled(busy)
                    .on_click(cx.listener(|t, _, w, cx| t.save_result(w, cx))),
                !(busy),
            ))
            .child(crate::ui::toolbar::pointer(
                button::secondary("take-ours-file", Size::Small)
                    .label(s::TAKE_OURS_FILE)
                    .tooltip(s::TAKE_FILE_TIP)
                    .disabled(busy)
                    .on_click(cx.listener(move |t, _, w, cx| {
                        t.resolve_path(p1.clone(), w, cx, move |r, p| async move {
                            let (r, p) = (&r, &p);
                            r.take_side(p, Side::Ours).await
                        })
                    })),
                !(busy),
            ))
            .child(crate::ui::toolbar::pointer(
                button::secondary("take-theirs-file", Size::Small)
                    .label(s::TAKE_THEIRS_FILE)
                    .tooltip(s::TAKE_FILE_TIP)
                    .disabled(busy)
                    .on_click(cx.listener(move |t, _, w, cx| {
                        t.resolve_path(p2.clone(), w, cx, move |r, p| async move {
                            let (r, p) = (&r, &p);
                            r.take_side(p, Side::Theirs).await
                        })
                    })),
                !(busy),
            ));
        let mut root = div().size_full().flex().flex_col().child(status);
        root = if ed.details {
            root.child(self.render_conflict_details(&doc, busy, cx))
        } else {
            root.child(cards)
        };
        root.child(footer).into_any_element()
    }

    /// Details: the two sides, the raw result with git's markers (editable for UTF-8 text),
    /// previous / next and the rarer "Keep both, incoming first".
    pub(in crate::ui::tab) fn render_conflict_details(
        &self,
        doc: &Doc,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use crate::ui::button::{self, Size};
        let theme = cx.theme().clone();
        let ed = self.conflict.as_ref().expect("open");
        let n = doc.conflicts();
        let has_base = doc.hunks().any(|h| h.base.is_some());
        let pane = |id: &'static str, title: String, view: &Entity<EditorState>| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    clip(id, title)
                        .px_2()
                        .py_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(Editor::new(view).h_full().readonly(true)),
                )
        };
        let sides = div()
            .flex_1()
            .min_h_0()
            .flex()
            .gap_1()
            .px_2()
            .child(pane(
                "ours-title",
                format!("{}: {}", s::OURS, ed.ours_name),
                &ed.ours_view,
            ))
            .child(pane(
                "theirs-title",
                format!("{}: {}", s::THEIRS, ed.theirs_name),
                &ed.theirs_view,
            ));
        let step = |id: &'static str, label: &'static str, d: isize| {
            crate::ui::toolbar::pointer(
                button::secondary(id, Size::Small)
                    .label(label)
                    .disabled(n < 2)
                    .on_click(cx.listener(move |t, _, w, cx| t.step_conflict(d, w, cx))),
                n >= 2,
            )
        };
        let bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .border_t_1()
            .border_b_1()
            .border_color(theme.border)
            .when(n > 0, |d| {
                d.child(div().flex_none().text_xs().child(format!(
                    "{} {} {} {n}",
                    s::CONFLICT_WORD,
                    ed.current + 1,
                    s::CONFLICT_N_OF
                )))
            })
            .child(step("conflict-prev", s::PREV_CONFLICT, -1))
            .child(step("conflict-next", s::NEXT_CONFLICT, 1))
            .child(crate::ui::toolbar::pointer(
                button::secondary("take-both-theirs", Size::Small)
                    .label(s::TAKE_BOTH_THEIRS_FIRST)
                    .disabled(busy || n == 0)
                    .on_click(cx.listener(|t, _, w, cx| t.take(Choice::TheirsThenOurs, w, cx))),
                !busy && n > 0,
            ));
        let result_title = if ed.editable {
            s::RESULT_EDITABLE
        } else {
            s::RESULT_READONLY
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(sides)
            .child(bar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .pt_1()
                    .child(
                        clip("result-title", result_title)
                            .flex_1()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground),
                    )
                    .when(has_base, |d| {
                        d.child(
                            clip("base-note", s::BASE_SHOWN)
                                .flex_shrink(1.)
                                .text_xs()
                                .text_color(theme.muted_foreground),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px_2()
                    .child(Editor::new(&ed.result).h_full().readonly(!ed.editable)),
            )
            .into_any_element()
    }

    /// The card for a conflict that is not about lines of text.
    pub(in crate::ui::tab) fn render_special(
        &self,
        c: &Conflict,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let ed = self.conflict.as_ref().expect("open");
        let path = ed.path.clone();
        let short = |e: &Option<conflict::StageEntry>| {
            e.as_ref()
                .map(|e| e.oid[..e.oid.len().min(10)].to_string())
                .unwrap_or_default()
        };
        let what = match c.kind {
            ConflictKind::DeletedByUs => s::DELETED_BY_US,
            ConflictKind::DeletedByThem => s::DELETED_BY_THEM,
            ConflictKind::AddedByUs => s::ADDED_BY_US,
            ConflictKind::AddedByThem => s::ADDED_BY_THEM,
            ConflictKind::BothDeleted => s::BOTH_DELETED,
            ConflictKind::Binary => s::BINARY_CONFLICT,
            ConflictKind::Submodule => s::SUBMODULE_CONFLICT,
            ConflictKind::Text => "",
        };
        let mut buttons: Vec<AnyElement> = Vec::new();
        let mut add = |id: &'static str, label: String, primary: bool, act: ResolveFn| {
            let p = path.clone();
            buttons.push(
                crate::ui::button::choice(id, primary, crate::ui::button::Size::Small)
                    .label(label)
                    .disabled(busy)
                    .on_click(cx.listener(move |t, _, w, cx| {
                        let act = act.clone();
                        t.resolve_path(p.clone(), w, cx, move |r, p| act(r, p))
                    }))
                    .into_any_element(),
            );
        };
        let keep = |r: Repo, p: String| -> smol::future::Boxed<Result<(), GitError>> {
            Box::pin(async move { r.keep_file(&p).await })
        };
        let delete = |r: Repo, p: String| -> smol::future::Boxed<Result<(), GitError>> {
            Box::pin(async move { r.delete_file(&p).await })
        };
        let ours = |r: Repo, p: String| -> smol::future::Boxed<Result<(), GitError>> {
            Box::pin(async move { r.take_side(&p, Side::Ours).await })
        };
        let theirs = |r: Repo, p: String| -> smol::future::Boxed<Result<(), GitError>> {
            Box::pin(async move { r.take_side(&p, Side::Theirs).await })
        };
        let u = &c.unmerged;
        match c.kind {
            ConflictKind::DeletedByUs
            | ConflictKind::DeletedByThem
            | ConflictKind::AddedByUs
            | ConflictKind::AddedByThem => {
                add("keep-file", s::KEEP_FILE.into(), true, Arc::new(keep));
                add(
                    "delete-file",
                    s::DELETE_FILE.into(),
                    false,
                    Arc::new(delete),
                );
            }
            ConflictKind::BothDeleted => {
                add(
                    "delete-file",
                    s::CONFIRM_DELETED.into(),
                    true,
                    Arc::new(delete),
                );
            }
            ConflictKind::Binary | ConflictKind::Text => {
                add(
                    "take-ours-file",
                    format!("{} ({})", s::TAKE_OURS_FILE, ed.ours_name),
                    false,
                    Arc::new(ours),
                );
                add(
                    "take-theirs-file",
                    format!("{} ({})", s::TAKE_THEIRS_FILE, ed.theirs_name),
                    false,
                    Arc::new(theirs),
                );
            }
            ConflictKind::Submodule => {
                for (id, label, side) in [
                    ("sub-ours", s::TAKE_OURS_COMMIT, &u.ours),
                    ("sub-theirs", s::TAKE_THEIRS_COMMIT, &u.theirs),
                ] {
                    if let Some(e) = side {
                        let oid = e.oid.clone();
                        add(
                            id,
                            format!("{label} {}", short(side)),
                            false,
                            Arc::new(move |r: Repo, p: String| -> smol::future::Boxed<Result<(), GitError>> {
                                let oid = oid.clone();
                                Box::pin(async move { r.take_submodule(&p, &oid).await })
                            }),
                        );
                    }
                }
                if u.ours.is_none() || u.theirs.is_none() {
                    add(
                        "delete-file",
                        s::DELETE_FILE.into(),
                        false,
                        Arc::new(delete),
                    );
                }
            }
        }
        let names = div()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(clip(
                "special-ours",
                format!("{}: {} {}", s::OURS, ed.ours_name, short(&u.ours)),
            ))
            .child(clip(
                "special-theirs",
                format!("{}: {} {}", s::THEIRS, ed.theirs_name, short(&u.theirs)),
            ));
        div()
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().child(format!("{path} {what}")))
            .child(names)
            .when(c.kind == ConflictKind::Submodule, |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(s::SUBMODULE_NOTE),
                )
            })
            .child(div().flex().flex_wrap().gap_2().children(buttons))
            .children(
                ed.preview
                    .as_ref()
                    .filter(|_| c.kind == ConflictKind::Binary)
                    .map(|v| self.render_file_view(v, cx)),
            )
            .into_any_element()
    }
}
