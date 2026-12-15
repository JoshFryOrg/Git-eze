//! The Updates page (phase 13c): RustyGit, git, gh and josh with the installed and latest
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
    /// Programs that are up to date are listed too.
    show_all: bool,
}

/// A program that is installed with nothing newer waiting: listed only after "Show all".
fn up_to_date(st: &ToolStatus) -> bool {
    st.installed.is_some() && !st.update_waiting()
}

fn tool_name(t: Tool) -> &'static str {
    match t {
        Tool::RustyGit => s::APP_NAME,
        Tool::Git => "git",
        Tool::Gh => "gh",
        Tool::Josh => "josh",
    }
}

fn error_message(e: &UpdateError) -> String {
    match e {
        UpdateError::GhMissing => s::UPD_GH_MISSING.into(),
        UpdateError::GhSignedOut => s::UPD_GH_SIGNED_OUT.into(),
        UpdateError::NoRelease => s::UPD_NO_RELEASE.into(),
        UpdateError::NoAsset(_) => {
            format!(
                "{} {} ({e})",
                s::UPD_JOSH_NO_ASSET,
                release::JOSH_INSTALL_DOCS
            )
        }
        other => format!("{} {other}", s::UPD_FAILED),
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
}

fn row_action(st: &ToolStatus, gh_ready: bool, p: Platform) -> RowAction {
    let waiting = st.update_waiting();
    match st.tool {
        Tool::RustyGit if waiting && gh_ready => {
            RowAction::SelfUpdate(st.latest_version().unwrap_or_default())
        }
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
        Tool::Git | Tool::Gh => match updates::update_command(st.tool, p.os) {
            // Without a known latest (git off Windows) the command is still offered.
            Some(c) if waiting || st.latest.is_none() => {
                if c.runnable {
                    RowAction::Command(c)
                } else {
                    RowAction::ShowCommand(c)
                }
            }
            _ => RowAction::None,
        },
        _ => RowAction::None,
    }
}

impl Workspace {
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

    /// Runs `work` off the UI thread with the page marked busy; `done` gets its result.
    fn run_update<T: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> Result<T, UpdateError> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let page = self.updates_page.get_or_insert_with(Default::default);
        page.busy = true;
        page.error = None;
        page.notice = Some(s::UPD_WORKING.into());
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_spawn(async move { work() }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(p) = this.updates_page.as_mut() {
                    p.busy = false;
                    p.notice = None;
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
                p.error = Some(format!(
                    "{} {}",
                    s::UPD_JOSH_NO_ASSET,
                    release::JOSH_INSTALL_DOCS
                ));
            }
            cx.notify();
            return;
        }
        let body = format!(
            "{} {}",
            s::UPD_JOSH_BODY,
            version.unwrap_or_else(|| s::UPD_LATEST.into())
        );
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::UPD_JOSH_TITLE, s::UPD_INSTALL),
            body,
            |this, w, cx| {
                let (gh, log) = (this.settings.gh(), this.log.clone());
                this.run_update(
                    w,
                    cx,
                    move || crate::josh::request_install(&gh, &log),
                    |this, path, _, cx| {
                        if let Some(p) = this.updates_page.as_mut() {
                            p.notice = Some(format!("{} {}", s::UPD_JOSH_DONE, path.display()));
                        }
                        app_state::check_updates(this.log.clone(), cx);
                        // The open repository finds the new josh on its next read.
                        this.refresh_soon(cx);
                    },
                );
            },
        );
    }

    fn confirm_self_update(
        &mut self,
        version: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::UPD_SELF_TITLE, s::UPD_SELF_OK),
            format!(
                "{} {version}",
                if Platform::current().os == Os::Windows {
                    s::UPD_SELF_BODY_MSI
                } else {
                    s::UPD_SELF_BODY
                }
            ),
            |this, w, cx| {
                let (gh, log) = (this.settings.gh(), this.log.clone());
                this.run_update(
                    w,
                    cx,
                    move || {
                        let data = crate::app::settings::data_dir();
                        let acct = updates::account_dir(&gh, &log, data.as_deref());
                        let runner = updates::gh_runner_in(
                            &gh,
                            &std::env::temp_dir(),
                            &log,
                            acct.as_deref(),
                        );
                        let rel = updates::latest_release(&runner, release::RUSTYGIT_REPO)?
                            .ok_or(UpdateError::NoRelease)?;
                        let exe = std::env::current_exe()
                            .map_err(|e| UpdateError::Failed(e.to_string()))?;
                        let work = crate::app::settings::data_dir()
                            .unwrap_or_else(std::env::temp_dir)
                            .join("update-download");
                        let done = updates::self_update(
                            &runner,
                            &rel,
                            Platform::current(),
                            &exe,
                            &work,
                            &updates::tar_program(),
                        )?;
                        if let updates::SelfUpdate::Installer(msi) = &done {
                            updates::start_installer(msi, &log)?;
                        }
                        Ok((exe, done))
                    },
                    |_, (exe, done), _, cx| match done {
                        // The installer replaces the program once this app has quit.
                        updates::SelfUpdate::Installer(_) => cx.quit(),
                        // The new program starts with the same session; this one quits. Not
                        // git, gh or josh: the app relaunching itself, so not through Runner.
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
            (s::UPD_CMD_TITLE, s::UPD_RUN),
            format!("{} {}", s::UPD_CMD_BODY, c.display()),
            move |this, w, cx| {
                let (c, git, log) = (c.clone(), this.settings.git(), this.log.clone());
                let shown = c.display();
                this.run_update(
                    w,
                    cx,
                    move || updates::run_update_command(&c, &git, &log),
                    move |this, (), _, cx| {
                        if let Some(p) = this.updates_page.as_mut() {
                            p.notice = Some(format!("{} {shown}", s::UPD_CMD_DONE));
                        }
                        app_state::check_updates(this.log.clone(), cx);
                    },
                );
            },
        );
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
                if waiting {
                    format!("{} •", s::TB_UPDATES)
                } else {
                    s::TB_UPDATES.to_string()
                },
            )
            .tooltip(s::CMD_UPDATES)
            .on_click(cx.listener(|this, _, _, cx| this.open_updates_page(cx)));
        if waiting {
            b = b.tooltip(s::UPD_BADGE_TIP);
        }
        b.into_any_element()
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
        let show_all = page.show_all;
        let mut hidden = 0usize;
        if let Some(r) = &report {
            let gh_ready = r.gh == GhState::Ready;
            for st in &r.tools {
                // josh is optional (folder views): not installed, its row shows only under
                // "Show all", where Install stays reachable.
                let josh_absent = st.tool == Tool::Josh && st.installed.is_none();
                if !show_all && (up_to_date(st) || josh_absent) {
                    hidden += 1;
                    continue;
                }
                let id = tool_name(st.tool);
                let installed = st
                    .installed
                    .clone()
                    .unwrap_or_else(|| s::UPD_NOT_INSTALLED.into());
                let latest = st
                    .latest_version()
                    // While gh is missing or signed out the banner above says so; the column
                    // does not repeat gh's own words ("gh is not signed in") on every row.
                    .or_else(|| st.latest_note.clone().filter(|_| gh_ready))
                    .unwrap_or_else(|| s::UPD_UNKNOWN.into());
                let clickable = !matches!(
                    row_action(st, gh_ready, p),
                    RowAction::None | RowAction::ShowCommand(_)
                );
                let action: AnyElement =
                    match row_action(st, gh_ready, p) {
                        RowAction::None => div()
                            .text_color(theme.muted_foreground)
                            .child(if st.update_waiting() || st.installed.is_none() {
                                ""
                            } else {
                                s::UPD_UP_TO_DATE
                            })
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
                            let ix = if st.tool == Tool::Git { 1usize } else { 2 };
                            crate::ui::button::secondary(
                                ("upd-act", ix),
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
                            format!("{} {}", s::UPD_CMD_SHOW, c.display()),
                        )
                        .into_any_element(),
                        RowAction::JoshDocs => crate::ui::button::secondary(
                            ("upd-act", 4usize),
                            crate::ui::button::Size::Small,
                        )
                        .label(release::JOSH_INSTALL_DOCS)
                        .on_click(|_, _, cx| cx.open_url(release::JOSH_INSTALL_DOCS))
                        .into_any_element(),
                    };
                table = table.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .py_1()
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
                                .child(crate::ui::toolbar::pointer(action, clickable)),
                        ),
                );
            }
            // Every row hidden ("Everything is up to date"): no column titles over nothing.
            if hidden == r.tools.len() {
                table = div();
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
                        crate::ui::button::secondary("upd-close", crate::ui::button::Size::Small)
                            .label(s::CLOSE)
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
                        .pt_2()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_color(theme.warning).child(t))
                        .when(t == s::UPD_GH_SIGNED_OUT, |d| {
                            d.child(crate::ui::toolbar::pointer(
                                crate::ui::button::secondary(
                                    "upd-sign-in",
                                    crate::ui::button::Size::Small,
                                )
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
            .when(report.is_some() && hidden > 0 && !show_all, |d| {
                d.when(
                    hidden == report.as_ref().map_or(0, |r| r.tools.len()),
                    |d| {
                        d.child(
                            div()
                                .pt_2()
                                .text_color(theme.muted_foreground)
                                .child(s::UPD_ALL_CURRENT),
                        )
                    },
                )
            })
            .when(report.is_some() && (hidden > 0 || show_all), |d| {
                d.child(
                    div().pt_2().child(crate::ui::toolbar::pointer(
                        crate::ui::button::ghost("upd-show-all", crate::ui::button::Size::Small)
                            .icon(if show_all {
                                crate::ui::icons::DISCLOSURE_OPEN
                            } else {
                                crate::ui::icons::DISCLOSURE_CLOSED
                            })
                            .label(if show_all {
                                s::UPD_SHOW_FEWER
                            } else {
                                s::UPD_SHOW_ALL
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(p) = this.updates_page.as_mut() {
                                    p.show_all = !p.show_all;
                                }
                                cx.notify();
                            })),
                        true,
                    )),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Os, Platform, RowAction, Tool, ToolStatus, row_action, up_to_date};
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
    fn only_programs_with_nothing_to_do_are_folded() {
        assert!(up_to_date(&st(Tool::Gh, Some("2.2.0"), Some("v2.2.0"))));
        assert!(up_to_date(&st(Tool::Git, Some("2.47.0"), None)));
        assert!(!up_to_date(&st(Tool::Gh, Some("2.1.0"), Some("v2.2.0"))));
        assert!(!up_to_date(&st(Tool::Josh, None, Some("r1"))));
    }

    #[test]
    fn actions_follow_the_versions_and_platform() {
        assert!(matches!(
            row_action(&st(Tool::RustyGit, Some("0.1.0"), Some("v0.2.0")), true, WIN),
            RowAction::SelfUpdate(v) if v == "0.2.0"
        ));
        assert!(matches!(
            row_action(
                &st(Tool::RustyGit, Some("0.1.0"), Some("v0.2.0")),
                false,
                WIN
            ),
            RowAction::None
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
    }
}
