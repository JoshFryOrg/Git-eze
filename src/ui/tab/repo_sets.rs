//! Workspaces (N3e): named sets of repositories opened together, with Fetch all and a status
//! overview (`app::repo_sets`). A workspace is a saved group; `Tab` is one repository view.

use gpui_kit::component::WindowExt as _;

use super::*;
use crate::app::catch_up::{self, CaughtUp, Left, Line};
use crate::app::repo_sets::{self, RepoLine};
use crate::ui::button::{self, Size};
use crate::ui::zoom::px;

/// What "Pull all" did to one repository, in plain words.
fn pulled_text(name: &str, l: &Line) -> String {
    let what = match &l.result {
        CaughtUp::Moved(n) => s::ws_moved(*n),
        CaughtUp::Already => s::WS_UP_TO_DATE.into(),
        CaughtUp::Left(Left::Paused) => s::WS_LEFT_PAUSED.into(),
        CaughtUp::Left(Left::NoBranch) => s::WS_LEFT_NO_BRANCH.into(),
        CaughtUp::Left(Left::NoUpstream) => s::WS_LEFT_NO_UPSTREAM.into(),
        CaughtUp::Left(Left::Changes) => s::WS_LEFT_CHANGES.into(),
        CaughtUp::Left(Left::Diverged { ahead, behind }) => s::ws_left_diverged(*ahead, *behind),
        CaughtUp::Left(Left::Failed(why)) => s::ws_left_failed(why),
    };
    match &l.branch {
        Some(b) => format!("{name}  ·  {b}  ·  {what}"),
        None => format!("{name}  ·  {what}"),
    }
}

fn line_text(name: &str, l: &RepoLine) -> String {
    if let Some(e) = &l.error {
        return format!("{name}: {e}");
    }
    let mut parts = vec![l.branch.clone().unwrap_or_else(|| s::WS_DETACHED.into())];
    if l.ahead > 0 {
        parts.push(format!("↑{}", l.ahead));
    }
    if l.behind > 0 {
        parts.push(format!("↓{}", l.behind));
    }
    parts.push(if l.changed == 0 {
        s::WS_CLEAN.to_string()
    } else {
        s::ws_changed(l.changed)
    });
    format!("{name}  ·  {}", parts.join("  "))
}

impl Tab {
    /// The repositories open in this window's tabs.
    fn window_repos(&self, cx: &App) -> Vec<PathBuf> {
        let Some(handle) = self.window_handle else {
            return self.root().into_iter().collect();
        };
        app_state::shells(cx)
            .into_iter()
            .filter(|(h, _)| *h == handle)
            .filter_map(|(_, s)| s.upgrade())
            .flat_map(|s| s.read(cx).tab_list(cx))
            .filter_map(|t| t.1)
            .collect()
    }

    /// "Workspaces": each saved set with Open, Status and Remove, and Save these tabs.
    pub(super) fn open_repo_sets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sets = app_state::settings(cx).repo_sets.clone();
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let mut body = div().flex().flex_col().gap_2().text_sm();
            if sets.is_empty() {
                body = body.child(div().text_color(theme.muted_foreground).child(s::WS_NONE));
            }
            for (i, (name, paths)) in sets.iter().enumerate() {
                let (wo, wv, wr) = (weak.clone(), weak.clone(), weak.clone());
                let (no, nv, nr) = (name.clone(), name.clone(), name.clone());
                body = body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            clip(
                                ("ws-name", i),
                                format!("{name}  ·  {}", s::ws_repos(paths.len())),
                            )
                            .flex_1(),
                        )
                        .child(
                            button::secondary(("ws-status", i), Size::Small)
                                .label(s::WS_STATUS)
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    let _ = wv
                                        .update(cx, |t, cx| t.repo_set_overview(nv.clone(), w, cx));
                                }),
                        )
                        .child(
                            button::danger(("ws-remove", i), Size::Small)
                                .label(s::WS_REMOVE)
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    let n = nr.clone();
                                    let _ = wr.update(cx, |t, cx| t.remove_repo_set(n, w, cx));
                                }),
                        )
                        .child(
                            button::primary(("ws-open", i), Size::Small)
                                .label(s::WS_OPEN)
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    let _ = wo.update(cx, |t, cx| t.open_repo_set(&no, cx));
                                }),
                        ),
                );
            }
            let ws = weak.clone();
            dialog.title(s::WS_TITLE).w(px(560.)).child(body).footer(
                crate::ui::pattern::dialog_footer()
                    .child(
                        button::secondary("ws-save", Size::Regular)
                            .label(s::WS_SAVE)
                            .on_click(move |_, w, cx| {
                                w.close_dialog(cx);
                                let _ = ws.update(cx, |t, cx| t.save_repo_set(w, cx));
                            }),
                    )
                    .child(
                        button::primary("ws-close", Size::Regular)
                            .label(s::CLOSE)
                            .on_click(|_, w, cx| w.close_dialog(cx)),
                    ),
            )
        });
    }

    /// Saves this window's open repositories under a name.
    pub(super) fn save_repo_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = repo_sets::dedup(self.window_repos(cx));
        if paths.is_empty() {
            self.op_error = Some(s::WS_NOTHING_OPEN.into());
            cx.notify();
            return;
        }
        self.prompt(
            window,
            cx,
            s::WS_SAVE.get(),
            vec![(s::WS_NAME.get(), String::new())],
            s::WS_SAVE_GO.get(),
            move |this, vals, _, cx| {
                let Some(name) = vals.first().and_then(|n| repo_sets::clean_name(n)) else {
                    this.op_error = Some(s::WS_NAME_NEEDED.into());
                    cx.notify();
                    return;
                };
                let paths = paths.clone();
                let n = name.clone();
                app_state::update_settings(cx, move |st| {
                    st.repo_sets.insert(n, paths);
                });
                this.op_notice = Some(s::ws_saved(&name));
                cx.notify();
            },
        );
    }

    /// Opens every repository of the set: this tab takes the first when it is empty, the rest
    /// open as tabs of this window; one already open somewhere is left where it is.
    pub(super) fn open_repo_set(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(paths) = app_state::settings(cx).repo_sets.get(name).cloned() else {
            return;
        };
        let handle = self.window_handle;
        let mut rest = paths.into_iter();
        if self.repo.is_none()
            && let Some(first) = rest.next()
        {
            self.open(first, cx);
        }
        let rest: Vec<PathBuf> = rest
            .filter(|p| {
                app_state::open_view(p, self.id, cx).is_none() && self.root().as_ref() != Some(p)
            })
            .collect();
        if let Some(h) = handle {
            cx.defer(move |cx| {
                for p in rest {
                    app_state::add_tab_to(h, Some(p), cx);
                }
            });
        }
    }

    fn remove_repo_set(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm(
            window,
            cx,
            s::WS_REMOVE_TITLE.get(),
            format!("{name}\n\n{}", s::WS_REMOVE_BODY),
            s::WS_REMOVE.get(),
            move |_, _, cx| {
                let n = name.clone();
                app_state::update_settings(cx, move |st| {
                    st.repo_sets.remove(&n);
                });
            },
        );
    }

    /// The set's status overview, read in the background, with Fetch all.
    pub(super) fn repo_set_overview(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(paths) = app_state::settings(cx).repo_sets.get(&name).cloned() else {
            return;
        };
        let (git, log) = (self.settings.git(), self.log.clone());
        cx.spawn_in(window, async move |this, cx| {
            let lines = async move { repo_sets::overview(&git, &paths, &log).await }.await;
            let _ = this.update_in(cx, |this, w, cx| this.overview_dialog(name, lines, w, cx));
        })
        .detach();
    }

    fn overview_dialog(
        &mut self,
        name: String,
        lines: Vec<RepoLine>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let mut body = div().flex().flex_col().gap_1().text_sm();
            for (i, l) in lines.iter().enumerate() {
                let colour = if l.error.is_some() {
                    theme.danger
                } else if l.clean() {
                    theme.muted_foreground
                } else {
                    theme.foreground
                };
                let path = l.path.clone();
                let weak = weak.clone();
                body = body.child(
                    div()
                        .id(("ws-line", i))
                        .radius_row()
                        .cursor_pointer()
                        .hover(|d| d.bg(theme.list_hover))
                        .text_color(colour)
                        .child(clip(
                            ("ws-line-text", i),
                            line_text(&app_state::settings(cx).repo_name(&l.path), l),
                        ))
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let p = path.clone();
                            let _ = weak.update(cx, |t, cx| t.open_or_focus(p, cx));
                        }),
                );
            }
            let (wf, n) = (weak.clone(), name.clone());
            let (wp, np) = (weak.clone(), name.clone());
            dialog
                .title(crate::msg!("ws-status-name", name))
                .w(px(600.))
                .child(body)
                .footer(
                    crate::ui::pattern::dialog_footer()
                        .child(
                            button::secondary("ws-fetch", Size::Regular)
                                .label(s::WS_FETCH_ALL)
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    let n = n.clone();
                                    let _ = wf.update(cx, |t, cx| t.fetch_repo_set(n, w, cx));
                                }),
                        )
                        .child(
                            button::secondary("ws-pull", Size::Regular)
                                .label(s::WS_PULL_ALL)
                                .tooltip(s::WS_PULL_ALL_TIP)
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    let n = np.clone();
                                    let _ = wp.update(cx, |t, cx| t.pull_repo_set(n, w, cx));
                                }),
                        )
                        .child(
                            button::primary("ws-ov-close", Size::Regular)
                                .label(s::CLOSE)
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        ),
                )
        });
    }

    fn open_or_focus(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.root().as_ref() == Some(&path) {
            return;
        }
        match self.window_handle {
            Some(h) if self.repo.is_some() => {
                cx.defer(move |cx| app_state::add_tab_to(h, Some(path), cx))
            }
            _ => self.open(path, cx),
        }
    }

    /// Fetches every repository of the set one after another, then shows the overview again.
    fn fetch_repo_set(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(paths) = app_state::settings(cx).repo_sets.get(&name).cloned() else {
            return;
        };
        let (git, log) = (self.settings.git(), self.log.clone());
        self.doing(s::FETCHING_ALL, &name);
        let shown = self.activity_begin(None, cx);
        cx.spawn_in(window, async move |this, cx| {
            let results =
                async move { repo_sets::fetch_all(&git, &paths, &log, false).await }.await;
            let failed = results.iter().filter(|(_, r)| r.is_err()).count();
            let _ = this.update_in(cx, |this, w, cx| {
                this.activity_over(shown, cx);
                this.op_notice = Some(s::ws_fetched(results.len() - failed, failed));
                this.repo_set_overview(name, w, cx);
            });
        })
        .detach();
    }

    /// "Pull all": every repository's branch catches up where nothing needs merging
    /// (`app::catch_up`), then what happened to each is listed.
    pub(super) fn pull_repo_set(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(paths) = app_state::settings(cx).repo_sets.get(&name).cloned() else {
            return;
        };
        let (git, log) = (self.settings.git(), self.log.clone());
        self.doing(s::PULLING_ALL, &name);
        let shown = self.activity_begin(None, cx);
        cx.spawn_in(window, async move |this, cx| {
            let lines = catch_up::all(&git, &paths, &log, false).await;
            let _ = this.update_in(cx, |this, w, cx| {
                this.activity_over(shown, cx);
                for l in &lines {
                    let path = l.path.clone();
                    cx.defer(move |cx| app_state::repo_changed(path, None, cx));
                }
                this.pulled_dialog(name, lines, w, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn pulled_dialog(
        &mut self,
        name: String,
        lines: Vec<Line>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let rows = lines.iter().enumerate().map(|(i, l)| {
                let (icon, colour) = match l.result {
                    CaughtUp::Left(_) => (crate::ui::icons::WARNING, theme.warning),
                    _ => (crate::ui::icons::DONE, theme.success),
                };
                div()
                    .id(("ws-pulled", i))
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(crate::ui::icons::row(icon).flex_none().text_color(colour))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(pulled_text(&app_state::settings(cx).repo_name(&l.path), l)),
                    )
            });
            let body = div().flex().flex_col().gap_2().text_sm().children(rows);
            dialog
                .title(crate::msg!("ws-pulled-title-name", name))
                .w(px(600.))
                .child(body)
                .footer(
                    crate::ui::pattern::dialog_footer().child(
                        button::primary("ws-pulled-close", Size::Regular)
                            .label(s::CLOSE)
                            .on_click(|_, w, cx| w.close_dialog(cx)),
                    ),
                )
        });
    }
}
