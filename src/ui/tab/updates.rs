//! The Updates page (phase 13c): Git-eze, git, gh and josh with the installed and latest
//! versions and an action each, shown in place of the graph like the settings page. The work is
//! in `crate::updates`; everything runs off the UI thread, and every install or command asks
//! first.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::ButtonVariant;

use super::*;
use crate::ui::zoom::px;
use crate::updates::release::{self, Os, Platform};
use crate::updates::{self, GhState, Tool, ToolStatus, UpdateError};

/// The page's own state: whether an action runs, and its last result.
#[derive(Default)]
pub(super) struct UpdatesPage {
    busy: bool,
    notice: Option<String>,
    error: Option<String>,
    pub(super) notes: Option<super::updates_notes::Notes>,
    pub(super) notes_asked: u64,
}

fn tool_name(t: Tool) -> &'static str {
    match t {
        Tool::App => s::APP_NAME.get(),
        Tool::Git => "git",
        Tool::Gh => "gh",
        Tool::Josh => "josh",
        Tool::Claude => s::UPD_CLAUDE.get(),
        Tool::Codex => s::UPD_CODEX.get(),
    }
}

pub(super) fn error_message(e: &UpdateError) -> String {
    match e {
        UpdateError::GhMissing => s::UPD_GH_MISSING.into(),
        UpdateError::GhSignedOut => s::UPD_GH_SIGNED_OUT.into(),
        UpdateError::NoRelease => s::UPD_NO_RELEASE.into(),
        UpdateError::NoAsset(_) => {
            crate::msg!(
                "upd-josh-no-asset-why",
                guide = release::JOSH_INSTALL_DOCS,
                why = e.to_string()
            )
        }
        UpdateError::Offline => s::UPD_OFFLINE.into(),
        UpdateError::RateLimited(Some(m)) => {
            crate::msg!("upd-limited-minutes-left", minutes = m)
        }
        UpdateError::RateLimited(None) => s::UPD_LIMITED.into(),
        other => crate::msg!("upd-failed-other", other = other.to_string()),
    }
}

/// What a row's button does.
enum RowAction {
    None,
    SelfUpdate(String),
    InstallJosh(Option<String>),
    Command(updates::UpdateCommand),
    ShowCommand(updates::UpdateCommand),
    JoshDocs,
    /// Claude Code is missing: a link to its install instructions.
    /// How its maker says to install it.
    Docs(&'static str),
}

fn row_action(st: &ToolStatus, gh_ready: bool, p: Platform) -> RowAction {
    let waiting = st.update_waiting();
    match st.tool {
        // Fetched as it was found: through gh, or directly.
        Tool::App if waiting => RowAction::SelfUpdate(st.latest_version().unwrap_or_default()),
        Tool::Josh => {
            if p.os == Os::Linux
                || st
                    .latest
                    .as_ref()
                    .is_some_and(|r| release::pick_josh(r, p).is_none())
            {
                RowAction::JoshDocs
            } else if gh_ready && (st.installed.is_none() || waiting) {
                RowAction::InstallJosh(st.latest_version())
            } else {
                RowAction::None
            }
        }
        Tool::Claude if st.installed.is_none() => RowAction::Docs(release::CLAUDE_INSTALL_DOCS),
        Tool::Codex if st.installed.is_none() => RowAction::Docs(release::CODEX_INSTALL_DOCS),
        Tool::Git | Tool::Gh | Tool::Claude | Tool::Codex => {
            match updates::update_command(st.tool, p.os) {
                // Without a known latest (git off Windows) the command is still offered.
                Some(c) if waiting || st.latest.is_none() => {
                    if c.runnable {
                        RowAction::Command(c)
                    } else {
                        RowAction::ShowCommand(c)
                    }
                }
                _ => RowAction::None,
            }
        }
        _ => RowAction::None,
    }
}

impl Tab {
    /// Opens the page; checks now if this run has no report yet.
    pub(super) fn open_updates_page(&mut self, cx: &mut Context<Self>) {
        self.updates_page = Some(UpdatesPage::default());
        self.settings_page = None;
        self.palette = None;
        self.sheet = false;
        let st = cx.global::<app_state::AppState>();
        if st.updates.is_none() && !st.update_checking {
            app_state::check_updates(self.log.clone(), cx);
        }
        cx.notify();
    }

    /// Awaits `work` with the page marked busy (no thread waits on it); `done` gets its result.
    fn run_update<T: 'static, F>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> F + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) where
        F: std::future::Future<Output = Result<T, UpdateError>> + 'static,
    {
        let page = self.updates_page.get_or_insert_with(Default::default);
        page.busy = true;
        page.error = None;
        page.notice = None;
        let shown = self.activity_begin(None, cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = work().await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(p) = this.updates_page.as_mut() {
                    p.busy = false;
                }
                match result.is_ok() {
                    true => this.activity_over(shown, cx),
                    false => this.activity_dropped(),
                }
                match result {
                    Ok(v) => done(this, v, window, cx),
                    Err(e) => {
                        let msg = error_message(&e);
                        match this.updates_page.as_mut() {
                            Some(p) => p.error = Some(msg),
                            None => this.op_error = Some(msg),
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// "Install josh" (the folder menu, the repository page, this page): asks, then downloads
    /// josh through gh into the tools folder.
    pub(super) fn confirm_install_josh(
        &mut self,
        version: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.updates_page.is_none() {
            self.open_updates_page(cx);
        }
        if Platform::current().os == Os::Linux {
            if let Some(p) = self.updates_page.as_mut() {
                p.error = Some(crate::msg!(
                    "upd-josh-no-asset-guide",
                    guide = release::JOSH_INSTALL_DOCS
                ));
            }
            cx.notify();
            return;
        }
        let body = crate::msg!(
            "upd-josh-body-version",
            version = version.unwrap_or_else(|| s::UPD_LATEST.into())
        );
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::UPD_JOSH_TITLE.get(), s::UPD_INSTALL.get()),
            body,
            |this, w, cx| {
                let (gh, log) = (this.settings.gh(), this.log.clone());
                this.doing(s::INSTALLING_JOSH, "");
                this.run_update(
                    w,
                    cx,
                    move || async move { crate::josh::request_install(&gh, &log).await },
                    |this, path, _, cx| {
                        if let Some(p) = this.updates_page.as_mut() {
                            p.notice =
                                Some(crate::msg!("upd-josh-done-path", path = path.display()));
                        }
                        app_state::check_updates(this.log.clone(), cx);
                        // The open repository finds the new josh on its next read.
                        this.refresh_soon(cx);
                    },
                );
            },
        );
    }

    /// What updating does. It closes every window, so it names the programs still running in
    /// their terminals.
    pub(super) fn self_update_body(&self, version: &str, cx: &Context<Self>) -> String {
        let body = if Platform::current().os == Os::Windows {
            s::UPD_SELF_BODY_MSI
        } else {
            s::UPD_SELF_BODY
        };
        let this = cx.entity_id();
        let mut running = self.terminal_running(cx);
        for (_, shell) in app_state::shells(cx) {
            if let Some(shell) = shell.upgrade() {
                running.extend(shell.read(cx).terminals_running(this, cx));
            }
        }
        let mut out = format!("{body} {version}");
        if !running.is_empty() {
            out.push_str("\n\n");
            out.push_str(&s::term_update_body(&super::terminal::named(&running)));
        }
        out
    }

    fn confirm_self_update(
        &mut self,
        version: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // One update at a time: both would share the same download folder.
        if self.updates_page.as_ref().is_some_and(|p| p.busy) {
            return;
        }
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::UPD_SELF_TITLE.get(), s::UPD_SELF_OK.get()),
            self.self_update_body(&version, cx),
            move |this, w, cx| {
                let (gh, log) = (this.settings.gh(), this.log.clone());
                this.doing(s::UPDATING_APP, &version);
                this.run_update(
                    w,
                    cx,
                    move || async move {
                        let data = crate::app::settings::data_dir();
                        let from = updates::direct::source(&gh, &log, data).await;
                        let (repo, rel) = from
                            .latest_app_release()
                            .await?
                            .ok_or(UpdateError::NoRelease)?;
                        let exe = std::env::current_exe()
                            .map_err(|e| UpdateError::Failed(e.to_string()))?;
                        let work = crate::app::settings::data_dir()
                            .unwrap_or_else(std::env::temp_dir)
                            .join("update-download");
                        let done = updates::self_update(
                            &from,
                            repo,
                            &rel,
                            Platform::current(),
                            &exe,
                            &work,
                            &updates::tar_program(),
                        )
                        .await?;
                        // Windows: a copy of the app runs the installer once the app has
                        // quit (`updates::finish`); its last screen starts the new version.
                        if let updates::SelfUpdate::Installer(msi) = &done {
                            updates::finish::start(&exe, msi)?;
                        }
                        Ok((exe, done))
                    },
                    // Quit so the installer can replace the program (its last screen starts
                    // the new one); a swapped program is started here (the app itself, the one
                    // spawn outside Runner).
                    |_, (exe, done), _, cx| match done {
                        updates::SelfUpdate::Installer(_) => cx.quit(),
                        updates::SelfUpdate::Swapped => {
                            if std::process::Command::new(&exe).spawn().is_ok() {
                                cx.quit();
                            }
                        }
                    },
                );
            },
        );
    }

    fn confirm_command(
        &mut self,
        c: updates::UpdateCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::UPD_CMD_TITLE.get(), s::UPD_RUN.get()),
            crate::msg!("upd-cmd-body-command", command = c.display()),
            move |this, w, cx| {
                let (c, git, log) = (c.clone(), this.settings.git(), this.log.clone());
                let shown = c.display();
                this.doing(s::RUNNING_COMMAND, &shown);
                this.run_update(
                    w,
                    cx,
                    move || async move { updates::run_update_command(&c, &git, &log).await },
                    move |this, (), _, cx| {
                        if let Some(p) = this.updates_page.as_mut() {
                            p.notice = Some(crate::msg!("upd-cmd-done-shown", shown));
                        }
                        app_state::check_updates(this.log.clone(), cx);
                    },
                );
            },
        );
    }

    /// A bar across the top of the window while a new Git-eze waits (maintainer, 2026-12-21:
    /// more than the dot): Update now asks as the Updates page does; Later hides it until a
    /// newer version. Updates to git, gh and josh keep only the dot.
    pub(super) fn render_update_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let later = self.settings.update_later.clone();
        let version = cx
            .global::<app_state::AppState>()
            .updates
            .as_ref()?
            .app_update_to_offer(later.as_deref())?;
        let theme = cx.theme().clone();
        let (v1, v2) = (version.clone(), version.clone());
        let busy = self.updates_page.as_ref().is_some_and(|p| p.busy);
        Some(
            div()
                .id("update-banner")
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .px_3()
                .h(rems(crate::ui::layout::GRAPH_BAR_H))
                .bg(theme.accent.opacity(0.18))
                .border_b_1()
                .border_color(theme.border)
                .child(
                    crate::ui::icons::inline(crate::ui::icons::WHATS_NEW).text_color(theme.accent),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(crate::msg!("upd-banner-version", version)),
                )
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::in_row(crate::ui::button::primary(
                        "update-now",
                        crate::ui::button::Size::Small,
                    ))
                    .label(s::UPD_BANNER_NOW)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.confirm_self_update(v1.clone(), w, cx)
                    })),
                    !busy,
                ))
                .child(crate::ui::toolbar::pointer(
                    crate::ui::button::in_row(crate::ui::button::secondary(
                        "update-later",
                        crate::ui::button::Size::Small,
                    ))
                    .label(s::UPD_BANNER_LATER)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let v = v2.clone();
                        app_state::update_settings(cx, move |st| st.update_later = Some(v));
                    })),
                    true,
                ))
                .into_any_element(),
        )
    }

    /// The toolbar's Updates button, marked when an update is waiting.
    pub(super) fn render_updates_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let waiting = cx
            .global::<app_state::AppState>()
            .updates
            .as_ref()
            .is_some_and(updates::Report::any_waiting);
        let mut b = self
            .tool(
                "updates",
                crate::ui::icons::WHATS_NEW,
                s::TB_UPDATES.to_string(),
            )
            .tooltip(s::CMD_UPDATES)
            .on_click(cx.listener(|this, _, _, cx| this.open_updates_page(cx)));
        if waiting {
            b = b.tooltip(s::UPD_BADGE_TIP);
        }
        // A filled dot on the button's corner while an update waits (a "•" after the word was
        // too small to notice, 2026-12-17).
        let theme = cx.theme();
        div()
            .relative()
            .child(b)
            .when(waiting, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(crate::ui::layout::BADGE_DOT_INSET))
                        .right(px(crate::ui::layout::BADGE_DOT_INSET))
                        .size(px(crate::ui::layout::BADGE_DOT))
                        .rounded_full()
                        .bg(theme.danger)
                        .border_1()
                        .border_color(theme.background),
                )
            })
            .into_any_element()
    }

    pub(super) fn render_updates_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = cx.global::<app_state::AppState>();
        let report = state.updates.clone();
        let checking = state.update_checking;
        let Some(page) = self.updates_page.as_ref() else {
            return div().into_any_element();
        };
        let busy = page.busy || checking;
        let p = Platform::current();
        let col = |w: f32, child: AnyElement| div().w(px(w)).flex_none().min_w_0().child(child);
        let header = div()
            .flex()
            .gap_3()
            .py_1()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.muted_foreground)
            .child(col(120., s::UPD_PROGRAM.into_any_element()))
            .child(col(180., s::UPD_INSTALLED.into_any_element()))
            .child(col(180., s::UPD_LATEST.into_any_element()))
            .child(div().flex_1().child(""));
        let mut table = div().flex().flex_col().child(header);
        let mut command_lines: Vec<String> = Vec::new();
        if let Some(r) = &report {
            let gh_ready = r.gh == GhState::Ready;
            for st in &r.tools {
                // Every program is listed, up to date or not (maintainer, 2026-12-16).
                let id = tool_name(st.tool);
                let installed = st
                    .installed
                    .clone()
                    .unwrap_or_else(|| s::UPD_NOT_INSTALLED.into());
                let latest = st
                    .latest_version()
                    // While gh is missing or signed out the banner above says so; the column
                    // does not repeat gh's own words ("gh is not signed in") on every row.
                    // Git-eze's own row is read without it, so its note is its own.
                    .or_else(|| {
                        let own = gh_ready || st.tool == Tool::App;
                        st.latest_note.clone().filter(|_| own)
                    })
                    .unwrap_or_else(|| s::UPD_UNKNOWN.into());
                let clickable = !matches!(
                    row_action(st, gh_ready, p),
                    RowAction::None | RowAction::ShowCommand(_)
                );
                let action: AnyElement =
                    match row_action(st, gh_ready, p) {
                        RowAction::None => div()
                            .text_color(theme.muted_foreground)
                            .child(
                                if st.update_waiting()
                                    || st.installed.is_none()
                                    || st.latest.is_none()
                                {
                                    ""
                                } else {
                                    s::UPD_UP_TO_DATE.get()
                                },
                            )
                            .into_any_element(),
                        RowAction::SelfUpdate(v) => crate::ui::button::primary(
                            ("upd-act", 0usize),
                            crate::ui::button::Size::Small,
                        )
                        .label(s::UPD_UPDATE)
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.confirm_self_update(v.clone(), w, cx)
                        }))
                        .into_any_element(),
                        RowAction::InstallJosh(v) => crate::ui::button::primary(
                            ("upd-act", 3usize),
                            crate::ui::button::Size::Small,
                        )
                        .label(if st.installed.is_some() {
                            s::UPD_UPDATE
                        } else {
                            s::UPD_INSTALL
                        })
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.confirm_install_josh(v.clone(), w, cx)
                        }))
                        .into_any_element(),
                        RowAction::Command(c) => {
                            command_lines.push(c.display());
                            let ix = match st.tool {
                                Tool::Git => 1usize,
                                Tool::Gh => 2,
                                Tool::Codex => 7,
                                _ => 5,
                            };
                            // A waiting update looks like every other one on the page: the
                            // main action (maintainer, 2026-12-18); "Run" stays secondary.
                            let kind = if st.update_waiting() {
                                crate::ui::button::Kind::Primary
                            } else {
                                crate::ui::button::Kind::Secondary
                            };
                            crate::ui::button::new(
                                ("upd-act", ix),
                                kind,
                                crate::ui::button::Size::Small,
                            )
                            .label(if st.update_waiting() {
                                s::UPD_UPDATE
                            } else {
                                s::UPD_RUN
                            })
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.confirm_command(c.clone(), w, cx)
                            }))
                            .into_any_element()
                        }
                        RowAction::ShowCommand(c) => clip(
                            ("upd-cmd", st.tool as usize),
                            crate::msg!("upd-cmd-show-command", command = c.display()),
                        )
                        .into_any_element(),
                        RowAction::JoshDocs => crate::ui::button::secondary(
                            ("upd-act", 4usize),
                            crate::ui::button::Size::Small,
                        )
                        .label(release::JOSH_INSTALL_DOCS)
                        .on_click(|_, _, cx| cx.open_url(release::JOSH_INSTALL_DOCS))
                        .into_any_element(),
                        RowAction::Docs(at) => crate::ui::button::secondary(
                            ("upd-docs", st.tool as usize),
                            crate::ui::button::Size::Small,
                        )
                        .label(s::UPD_HOW_TO_INSTALL)
                        .on_click(move |_, _, cx| cx.open_url(at))
                        .into_any_element(),
                    };
                let notes = self.render_notes_button(st, cx);
                let row = div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(col(
                        120.,
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(id)
                            .into_any_element(),
                    ))
                    .child(col(
                        180.,
                        clip(("upd-i", st.tool as usize), installed).into_any_element(),
                    ))
                    .child(col(
                        180.,
                        clip(("upd-l", st.tool as usize), latest).into_any_element(),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_3()
                            .child(crate::ui::toolbar::pointer(action, clickable))
                            .children(notes),
                    );
                table = table.child(
                    div()
                        .py_2()
                        .child(row)
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(super::updates_notes::purpose(st.tool)),
                        )
                        .children(self.render_notes(st.tool, cx)),
                );
            }
        }
        let gh_line = report.as_ref().and_then(|r| match r.gh {
            GhState::Missing => Some(s::UPD_GH_MISSING),
            GhState::SignedOut => Some(s::UPD_GH_SIGNED_OUT),
            GhState::Ready => None,
        });
        div()
            .id("updates-page")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scrollbar()
            .px_4()
            .py_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(s::UPD_TITLE),
                    )
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::primary("upd-check", crate::ui::button::Size::Small)
                            .label(if checking {
                                s::UPD_CHECKING
                            } else {
                                s::UPD_CHECK_NOW
                            })
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, _, cx| {
                                app_state::check_updates(this.log.clone(), cx);
                                cx.notify();
                            })),
                        !(busy),
                    ))
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::icon(
                            "upd-close",
                            crate::ui::icons::CLOSE,
                            s::CLOSE,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.updates_page = None;
                            cx.notify();
                        })),
                        true,
                    )),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(s::UPD_NOTE),
            )
            .when_some(gh_line, |d, t| {
                d.child(
                    div()
                        // A margin, not padding: the least height is the button's own.
                        .mt_2()
                        .flex()
                        .min_h(rems(crate::ui::layout::ROW_BUTTON_H))
                        .items_center()
                        .gap_2()
                        .child(div().text_color(theme.warning).child(t))
                        .when(t == s::UPD_GH_SIGNED_OUT, |d| {
                            d.child(crate::ui::toolbar::pointer(
                                crate::ui::button::in_row(crate::ui::button::secondary(
                                    "upd-sign-in",
                                    crate::ui::button::Size::Small,
                                ))
                                .label(s::UPD_SIGN_IN)
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.open_sign_in(None, w, cx)),
                                ),
                                true,
                            ))
                        }),
                )
            })
            .when_some(page.error.clone(), |d, e| {
                d.child(div().pt_2().text_color(theme.danger).child(e))
            })
            .when_some(page.notice.clone(), |d, n| {
                d.child(div().pt_2().text_color(theme.muted_foreground).child(n))
            })
            .when(report.is_none() && !checking, |d| {
                d.child(div().pt_2().child(s::UPD_NEVER))
            })
            .child(div().pt_3().child(table))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Os, Platform, RowAction, Tool, ToolStatus, row_action};
    use crate::updates::release::Release;

    fn st(tool: Tool, installed: Option<&str>, tag: Option<&str>) -> ToolStatus {
        ToolStatus {
            tool,
            installed: installed.map(str::to_string),
            latest: tag.map(|t| Release {
                tag_name: t.into(),
                assets: vec![],
            }),
            latest_note: None,
        }
    }

    const WIN: Platform = Platform {
        os: Os::Windows,
        arch: "x86_64",
    };
    const LINUX: Platform = Platform {
        os: Os::Linux,
        arch: "x86_64",
    };

    #[test]
    fn actions_follow_the_versions_and_platform() {
        assert!(matches!(
            row_action(&st(Tool::App, Some("0.1.0"), Some("v0.2.0")), true, WIN),
            RowAction::SelfUpdate(v) if v == "0.2.0"
        ));
        assert!(matches!(
            row_action(&st(Tool::App, Some("0.1.0"), Some("v0.2.0")), false, WIN),
            RowAction::SelfUpdate(v) if v == "0.2.0"
        ));
        assert!(matches!(
            row_action(&st(Tool::Gh, Some("2.1.0"), None), false, WIN),
            RowAction::Command(_)
        ));
        assert!(matches!(
            row_action(&st(Tool::Gh, Some("2.1.0"), Some("v2.2.0")), true, WIN),
            RowAction::Command(_)
        ));
        assert!(matches!(
            row_action(&st(Tool::Gh, Some("2.2.0"), Some("v2.2.0")), true, WIN),
            RowAction::None
        ));
        assert!(matches!(
            row_action(&st(Tool::Git, Some("2.47.0"), None), true, LINUX),
            RowAction::ShowCommand(_)
        ));
        assert!(matches!(
            row_action(&st(Tool::Josh, None, Some("r1")), true, LINUX),
            RowAction::JoshDocs
        ));
        assert!(matches!(
            row_action(&st(Tool::Claude, None, None), true, WIN),
            RowAction::Docs(crate::updates::release::CLAUDE_INSTALL_DOCS)
        ));
        assert!(matches!(
            row_action(
                &st(Tool::Claude, Some("2.1.348"), Some("v2.1.348")),
                true,
                WIN
            ),
            RowAction::None
        ));
        assert!(matches!(
            row_action(
                &st(Tool::Claude, Some("2.1.346"), Some("v2.1.348")),
                true,
                WIN
            ),
            RowAction::Command(_)
        ));
        assert!(matches!(
            row_action(&st(Tool::Codex, None, Some("rust-v0.180.0")), true, WIN),
            RowAction::Docs(crate::updates::release::CODEX_INSTALL_DOCS)
        ));
        assert!(matches!(
            row_action(&st(Tool::Codex, Some("0.179.0"), Some("rust-v0.180.0")), true, WIN),
            RowAction::Command(c) if c.display() == "codex update"
        ));
        assert!(matches!(
            row_action(
                &st(Tool::Codex, Some("0.180.0"), Some("rust-v0.180.0")),
                true,
                WIN
            ),
            RowAction::None
        ));
        assert!(matches!(
            row_action(&st(Tool::Claude, Some("2.0.14"), None), true, LINUX),
            RowAction::Command(c) if c.display() == "claude update"
        ));
    }
}
