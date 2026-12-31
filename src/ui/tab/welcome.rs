//! The first-launch welcome (phase 18c, plan `simple-by-default.md` S2): three short screens in a
//! centred card (open a repository, sign in to GitHub, pick a theme), each skippable. Shown once,
//! when the app starts with no repository, no session and `welcome_done` unset; the palette's
//! "Show welcome again" opens it later. git and gh are checked quietly: only a missing git is
//! mentioned (it is required), and a missing gh only changes the sign-in screen.

use super::*;
use crate::app::settings::ThemeChoice;
use crate::ui::icons;
use crate::ui::size;
use crate::ui::zoom::px;
use crate::updates::{self, Tool, UpdateCommand};
use gpui_kit::component::Disableable as _;

/// The number of screens.
pub(super) const STEPS: usize = 3;

/// The welcome's state, on the tab that shows it.
pub(super) struct Welcome {
    /// 0: open a repository, 1: sign in, 2: pick a theme.
    pub step: usize,
    pub focus: FocusHandle,
    /// A repository was already open when the welcome opened (so opening one does not move on).
    pub had_repo: bool,
    /// gh could not be started (checked off the UI thread when the welcome opens).
    pub gh_missing: bool,
    /// An install is running.
    pub installing: bool,
    /// The last install's result.
    pub install_note: Option<Result<String, String>>,
}

/// One theme preview's colours, read from the app's theme file.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Swatch {
    pub background: String,
    pub foreground: String,
    pub muted: String,
    pub primary: String,
    pub border: String,
}

/// The colours of the theme called `name` in the theme file `json`, for a preview. Pure.
pub(super) fn swatch(json: &str, name: &str) -> Option<Swatch> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let t = v["themes"]
        .as_array()?
        .iter()
        .find(|t| t["name"].as_str() == Some(name))?;
    let c = |k: &str| t["colors"][k].as_str().map(str::to_string);
    Some(Swatch {
        background: c("background")?,
        foreground: c("foreground")?,
        muted: c("muted.background")?,
        primary: c("primary.background")?,
        border: c("border")?,
    })
}

/// The next screen after `step`, or `None` when `step` was the last. Pure.
pub(super) fn next_step(step: usize) -> Option<usize> {
    (step + 1 < STEPS).then_some(step + 1)
}

fn hex(c: &str) -> Hsla {
    Rgba::try_from(c).map(Hsla::from).unwrap_or_default()
}

fn theme_label(c: ThemeChoice) -> &'static str {
    match c {
        ThemeChoice::Dark => s::THEME_DARK.get(),
        ThemeChoice::Light => s::THEME_LIGHT.get(),
        ThemeChoice::Midnight => s::THEME_MIDNIGHT.get(),
        ThemeChoice::Paper => s::THEME_PAPER.get(),
        ThemeChoice::System => s::THEME_SYSTEM.get(),
    }
}

/// The welcome card's height, in rems: the tallest step (the themes) without scrolling.
const WELCOME_CARD_H: f32 = 30.;
impl Tab {
    /// Opens the welcome on this tab (first launch, or "Show welcome again").
    pub(super) fn open_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.palette = None;
        self.sheet = false;
        self.welcome = Some(Welcome {
            step: 0,
            focus,
            had_repo: self.repo.is_some(),
            gh_missing: false,
            installing: false,
            install_note: None,
        });
        let (gh, log) = (app_state::settings(cx).gh(), self.log.clone());
        cx.spawn(async move |this, cx| {
            let missing = async move {
                let r = crate::git::Runner::new(gh, std::env::temp_dir(), log);
                matches!(
                    r.run_async(["--version"], crate::git::Mode::Background)
                        .await,
                    Err(GitError::Spawn { .. })
                )
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(w) = this.welcome.as_mut() {
                    w.gh_missing = missing;
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Closes the welcome for good (Finish or Skip): it never shows by itself again.
    pub(super) fn close_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.welcome = None;
        app_state::update_settings(cx, |s| s.welcome_done = true);
        self.settings.welcome_done = true;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn welcome_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(w) = self.welcome.as_mut() else {
            return;
        };
        match next_step(w.step) {
            Some(n) => {
                w.step = n;
                cx.notify();
            }
            None => self.close_welcome(window, cx),
        }
    }

    fn welcome_back(&mut self, cx: &mut Context<Self>) {
        if let Some(w) = self.welcome.as_mut() {
            w.step = w.step.saturating_sub(1);
            cx.notify();
        }
    }

    /// Moves on from the first screen once a repository opened from it has loaded.
    pub(super) fn welcome_follow_repo(&mut self) {
        if let Some(w) = self.welcome.as_mut()
            && w.step == 0
            && !w.had_repo
            && self.repo.is_some()
        {
            w.had_repo = true;
            w.step = 1;
        }
    }

    fn welcome_theme_step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let all = ThemeChoice::ALL;
        let cur = app_state::settings(cx).theme;
        let i = all.iter().position(|c| *c == cur).unwrap_or(0) as isize;
        let next = all[(i + delta).rem_euclid(all.len() as isize) as usize];
        app_state::update_settings(cx, |s| s.theme = next);
    }

    /// Runs the install command for git or gh (a user action, logged).
    fn welcome_install(&mut self, c: UpdateCommand, cx: &mut Context<Self>) {
        let Some(w) = self.welcome.as_mut() else {
            return;
        };
        if w.installing {
            return;
        }
        w.installing = true;
        w.install_note = None;
        let (git, log) = (app_state::settings(cx).git(), self.log.clone());
        cx.spawn(async move |this, cx| {
            let r = async move { updates::run_update_command(&c, &git, &log).await }.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(w) = this.welcome.as_mut() {
                    w.installing = false;
                    w.install_note = Some(match r {
                        Ok(()) => Ok(s::WELCOME_INSTALLED.to_string()),
                        Err(e) => Err(e.to_string()),
                    });
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The welcome card over the whole tab, or nothing when it is closed.
    pub(super) fn render_welcome_flow(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let w = self.welcome.as_ref()?;
        let theme = cx.theme().clone();
        let step = w.step;
        let last = next_step(step).is_none();
        let title = [
            s::WELCOME_OPEN_TITLE,
            s::WELCOME_SIGNIN_TITLE,
            s::WELCOME_THEME_TITLE,
        ][step];
        let body = match step {
            0 => self.welcome_open_step(cx),
            1 => self.welcome_signin_step(w, cx),
            _ => self.welcome_theme_step_view(cx),
        };
        let dots = div()
            .flex()
            .items_center()
            .gap_1()
            .children((0..STEPS).map(|i| {
                div().size(rems(0.5)).rounded_full().bg(if i == step {
                    theme.primary
                } else {
                    theme.border
                })
            }))
            .child(
                div()
                    .ml_1()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(crate::msg!("welcome-step", step = step + 1, total = STEPS)),
            );
        let footer = div()
            .flex()
            .items_center()
            .map(size::gap)
            .child(dots)
            .child(div().flex_1())
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::ghost("welcome-skip", crate::ui::button::Size::Regular)
                    .label(s::WELCOME_SKIP)
                    .tooltip(s::KEY_ESCAPE)
                    .on_click(cx.listener(|this, _, w, cx| this.close_welcome(w, cx))),
                true,
            ))
            .when(step > 0, |d| {
                d.child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("welcome-back", crate::ui::button::Size::Regular)
                        .label(s::WELCOME_BACK)
                        .on_click(cx.listener(|this, _, _, cx| this.welcome_back(cx))),
                    true,
                ))
            })
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::primary("welcome-next", crate::ui::button::Size::Regular)
                    .label(if last {
                        s::WELCOME_FINISH
                    } else {
                        s::WELCOME_NEXT
                    })
                    .tooltip(s::KEY_ENTER)
                    .on_click(cx.listener(|this, _, w, cx| this.welcome_next(w, cx))),
                true,
            ));
        let git_missing = self.git_version.is_err();
        let card = div()
            .id("welcome-card")
            .w(rems(34.))
            // One height on every step, the footer pinned to the bottom, so Back and Next stay
            // under the pointer (maintainer, D1, 2026-12-15); a short window scrolls the body.
            .h(rems(WELCOME_CARD_H))
            .max_w(relative(0.92))
            .max_h(relative(0.92))
            .flex()
            .flex_col()
            .gap_4()
            .p(rems(1.5))
            .radius_overlay()
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_lg()
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .when(git_missing, |d| d.child(self.welcome_git_missing(w, cx)))
            .child(
                div()
                    .id("welcome-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(body),
            )
            .child(footer);
        Some(
            div()
                .id("welcome")
                .key_context("Welcome")
                .track_focus(&w.focus)
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.background.opacity(0.92))
                // The card is the whole window for now: clicks do not reach what is behind it.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_key_down(cx.listener(move |this, e: &KeyDownEvent, w, cx| {
                    let k = &e.keystroke;
                    if k.modifiers.modified() {
                        return;
                    }
                    match k.key.as_str() {
                        "enter" => this.welcome_next(w, cx),
                        "escape" => this.close_welcome(w, cx),
                        "left" if step == 2 => this.welcome_theme_step(-1, cx),
                        "right" if step == 2 => this.welcome_theme_step(1, cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                .child(card)
                .into_any_element(),
        )
    }

    /// The one line shown on every screen while git is missing, with its Install button (or the
    /// command, where it needs a terminal).
    fn welcome_git_missing(&self, w: &Welcome, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let c = updates::install_command(Tool::Git, updates::release::Platform::current().os);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .radius_box()
            .border_1()
            .border_color(theme.danger)
            .child(div().text_color(theme.danger).child(s::WELCOME_GIT_MISSING))
            .children(c.map(|c| {
                self.install_control(
                    "welcome-install-git",
                    s::WELCOME_INSTALL_GIT.get(),
                    c,
                    w,
                    cx,
                )
            }))
            .into_any_element()
    }

    /// An Install button for a runnable command, else the command to run in a terminal; then the
    /// last install's result.
    fn install_control(
        &self,
        id: &'static str,
        label: &'static str,
        c: UpdateCommand,
        w: &Welcome,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let shown = c.display();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(if c.runnable {
                crate::ui::toolbar::pointer(
                    crate::ui::button::secondary(id, crate::ui::button::Size::Regular)
                        .icon(icons::DOWNLOAD)
                        .label(if w.installing {
                            s::WELCOME_INSTALLING.get()
                        } else {
                            label
                        })
                        .disabled(w.installing)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.welcome_install(c.clone(), cx)),
                        ),
                    !w.installing,
                )
                .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(s::WELCOME_RUN_IN_TERMINAL),
                    )
                    .child(
                        div()
                            .font_family(theme.mono_font_family.clone())
                            .child(shown),
                    )
                    .into_any_element()
            })
            .when_some(w.install_note.clone(), |d, n| {
                d.child(match n {
                    Ok(m) => div().text_color(theme.success).child(m),
                    Err(e) => div().text_color(theme.danger).child(e),
                })
            })
            .into_any_element()
    }

    fn welcome_open_step(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let opened = self
            .repo
            .as_ref()
            .filter(|_| self.welcome.as_ref().is_some_and(|w| w.had_repo))
            .map(|_| self.tab_title(cx));
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::WELCOME_OPEN_BODY),
            )
            .when_some(opened, |d, name| {
                d.child(
                    div()
                        .text_color(theme.success)
                        .child(crate::msg!("welcome-opened-name", name)),
                )
            })
            .child(self.open_buttons("welcome", cx))
            .child(self.recent_list("welcome-recent", 5, cx))
            .into_any_element()
    }

    fn welcome_signin_step(&self, w: &Welcome, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let gh = updates::install_command(Tool::Gh, updates::release::Platform::current().os);
        // Once an account is signed in (here or before), the screen says so instead of offering
        // the sign-in again.
        let signed_in = cx
            .global::<app_state::AppState>()
            .gh_accounts
            .as_ref()
            .and_then(|l| l.first())
            .map(|a| a.login.clone());
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::WELCOME_SIGNIN_BODY),
            )
            .map(|d| {
                if let Some(login) = signed_in {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icons::toolbar(icons::SIGNED_IN).text_color(theme.green))
                            .child(crate::msg!("si-signed-in-as-login", login)),
                    )
                } else if w.gh_missing {
                    d.child(div().child(s::WELCOME_GH_MISSING))
                        .children(gh.map(|c| {
                            self.install_control(
                                "welcome-install-gh",
                                s::WELCOME_INSTALL_GH.get(),
                                c,
                                w,
                                cx,
                            )
                        }))
                } else {
                    d.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .map(size::gap)
                            .child(crate::ui::toolbar::pointer(
                                crate::ui::button::primary(
                                    "welcome-signin",
                                    crate::ui::button::Size::Regular,
                                )
                                .icon(icons::ADD_ACCOUNT)
                                .label(s::WELCOME_SIGNIN)
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.open_sign_in(None, w, cx)),
                                ),
                                true,
                            )),
                    )
                }
            })
            .into_any_element()
    }

    fn welcome_theme_step_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let current = app_state::settings(cx).theme;
        let os = cx.window_appearance();
        let previews = ThemeChoice::ALL.iter().enumerate().map(|(i, &choice)| {
            let chosen = choice == current;
            // "Follow the system" shows the dark and the light theme side by side.
            let halves: Vec<Swatch> = match choice {
                ThemeChoice::System => [ThemeChoice::Dark, ThemeChoice::Light]
                    .iter()
                    .filter_map(|c| swatch(app_state::THEMES, app_state::theme_name(*c, os)))
                    .collect(),
                c => swatch(app_state::THEMES, app_state::theme_name(c, os))
                    .into_iter()
                    .collect(),
            };
            div()
                .id(("welcome-theme", i))
                .flex()
                .flex_col()
                .gap_1()
                .w(rems(7.5))
                .radius_box()
                .cursor_pointer()
                .hover(|d| d.bg(theme.list_hover))
                .on_click(move |_, _, cx| {
                    app_state::update_settings(cx, |s| s.theme = choice);
                })
                .child(
                    div()
                        .relative()
                        .h(rems(4.5))
                        .flex()
                        .radius_box()
                        .overflow_hidden()
                        .border_2()
                        .border_color(if chosen { theme.primary } else { theme.border })
                        .children(halves.into_iter().map(|sw| {
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(rems(0.3))
                                .p(rems(0.4))
                                .bg(hex(&sw.background))
                                .child(
                                    div()
                                        .h(rems(0.4))
                                        .w(relative(0.8))
                                        .radius_row()
                                        .bg(hex(&sw.foreground)),
                                )
                                .child(
                                    div()
                                        .h(rems(0.4))
                                        .w(relative(0.6))
                                        .radius_row()
                                        .bg(hex(&sw.muted)),
                                )
                                .child(
                                    div()
                                        .h(rems(0.4))
                                        .w(relative(0.7))
                                        .radius_row()
                                        .bg(hex(&sw.border)),
                                )
                                .child(
                                    div()
                                        .h(rems(0.6))
                                        .w(relative(0.45))
                                        .radius_row()
                                        .bg(hex(&sw.primary)),
                                )
                        }))
                        .when(chosen, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top(rems(0.25))
                                    .right(rems(0.25))
                                    .rounded_full()
                                    .bg(theme.primary)
                                    .text_color(theme.primary_foreground)
                                    .p(rems(0.1))
                                    .child(crate::ui::icons::inline(icons::CHOSEN)),
                            )
                        }),
                )
                .child(
                    div()
                        .text_sm()
                        .when(!chosen, |d| d.text_color(theme.muted_foreground))
                        .child(theme_label(choice)),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(s::WELCOME_THEME_BODY),
            )
            .child(div().flex().flex_wrap().gap_3().children(previews))
            .into_any_element()
    }

    /// Open folder… and Clone…: the welcome's first screen and the empty window.
    pub(super) fn open_buttons(&self, id: &'static str, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .map(size::gap)
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::primary((id, 0usize), crate::ui::button::Size::Regular)
                    .icon(icons::OPEN_REPO)
                    .label(s::WELCOME_OPEN_FOLDER)
                    .on_click(cx.listener(|this, _, w, cx| this.on_open(&OpenRepo, w, cx))),
                true,
            ))
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::secondary((id, 1usize), crate::ui::button::Size::Regular)
                    .icon(icons::CLONE)
                    .label(s::WELCOME_CLONE)
                    .on_click(cx.listener(|this, _, w, cx| this.clone_dialog(w, cx))),
                true,
            ))
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::secondary((id, 2usize), crate::ui::button::Size::Regular)
                    .icon(icons::NEW_REPO)
                    .label(s::NEW_REPO_MENU)
                    .on_click(cx.listener(|this, _, w, cx| this.new_repo_dialog(w, cx))),
                true,
            ))
            .into_any_element()
    }

    /// Up to `max` repositories (pinned first, then recent) by name, the folder in the tooltip.
    /// Click opens it here; nothing at all when there are none.
    pub(super) fn recent_list(
        &self,
        id: &'static str,
        max: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let settings = app_state::settings(cx);
        let paths: Vec<PathBuf> = settings
            .pinned
            .iter()
            .chain(settings.unpinned_recent())
            .take(max)
            .cloned()
            .collect();
        if paths.is_empty() {
            return div().into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_color(theme.muted_foreground).child(s::RECENT))
            .children(paths.into_iter().enumerate().map(|(i, path)| {
                // Takes it off the list (a moved or deleted folder) without opening it.
                let forget = div()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::ghost((id, i + 20_000), crate::ui::button::Size::Small)
                            .label("×")
                            .tooltip(s::RECENT_FORGET)
                            .on_click({
                                let path = path.clone();
                                move |_, _, cx| {
                                    cx.stop_propagation();
                                    app_state::update_settings(cx, |s| s.forget_recent(&path));
                                }
                            }),
                        true,
                    ));
                self.repo_row((id, i), path, Some(forget), cx)
            }))
            .into_any_element()
    }

    /// One repository to open: its name, the folder in the tooltip, a click opens it here.
    fn repo_row(
        &self,
        (id, i): (&'static str, usize),
        path: PathBuf,
        end: Option<Div>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let weak = cx.entity().downgrade();
        let name = app_state::settings(cx).repo_name(&path);
        let tip = path.display().to_string();
        div()
            .id((id, i))
            .debug_selector(|| format!("{id}-{i}"))
            // As tall with nothing at its end as with the × of a recent one.
            .min_h(px(32.))
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .radius_box()
            .cursor_pointer()
            .hover(|s| s.bg(theme.list_hover))
            .child(icons::toolbar(icons::REPO).text_color(theme.muted_foreground))
            .child(crate::ui::labels::clip_with_tip((id, i + 10_000), name, tip).flex_1())
            .children(end)
            .on_click(cx.listener({
                let path = path.clone();
                move |this, _, w, cx| this.open_repo_in(path.clone(), tools::Target::Here, w, cx)
            }))
            .context_menu(crate::ui::menus::full(move |menu, _, cx| {
                recent_menu(menu, &weak, &path, cx)
            }))
            .into_any_element()
    }

    /// The repositories folder on the empty window: what is in it and not listed above already,
    /// or the way to choose one.
    pub(super) fn folder_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let settings = app_state::settings(cx);
        let choose = |label: s::Text| {
            crate::ui::toolbar::pointer(
                crate::ui::button::ghost("repos-folder", crate::ui::button::Size::Small)
                    .label(label)
                    .on_click(|_, _, cx| app_state::choose_repos_folder(cx)),
                true,
            )
        };
        let Some(folder) = settings.repos_folder.clone() else {
            return div()
                .flex()
                .justify_center()
                .child(choose(s::REPOS_FOLDER_CHOOSE))
                .into_any_element();
        };
        let key = |p: &PathBuf| crate::app::hub::key(p);
        let above: std::collections::HashSet<_> = settings
            .pinned
            .iter()
            .chain(&settings.recent)
            .map(key)
            .collect();
        let rest = app_state::folder_repos(cx).map(|found| {
            let new = found.iter().filter(|p| !above.contains(&key(p)));
            new.cloned().collect::<Vec<_>>()
        });
        let shown = folder.display().to_string();
        let name = settings.repo_name(&folder);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(theme.muted_foreground)
                    .child(
                        crate::ui::labels::clip_with_tip(
                            "repos-folder-in",
                            crate::msg!("repos-folder-in", folder = name),
                            shown,
                        )
                        .flex_1(),
                    )
                    .child(choose(s::REPOS_FOLDER_CHANGE)),
            )
            .when(rest.as_ref().is_some_and(Vec::is_empty), |d| {
                d.child(crate::ui::pattern::empty(s::REPOS_FOLDER_NONE, cx))
            })
            .children(
                (rest.unwrap_or_default().into_iter().enumerate())
                    .map(|(i, path)| self.repo_row(("folder-repo", i), path, None, cx)),
            )
            .into_any_element()
    }
}

/// A recent repository's right-click menu: open here, in a new tab or window, and pin or unpin.
fn recent_menu(
    menu: PopupMenu,
    weak: &WeakEntity<Tab>,
    path: &std::path::Path,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let pinned = app_state::settings(cx).pinned.iter().any(|p| p == path);
    // One listed only because it is in the repositories folder has nothing to be taken off.
    let listed = pinned || app_state::settings(cx).recent.iter().any(|p| p == path);
    let open = |label: &'static str, target: tools::Target| {
        let (weak, path) = (weak.clone(), path.to_path_buf());
        PopupMenuItem::new(label).on_click(move |_, w, cx| {
            let _ = weak.update(cx, |t, cx| t.open_repo_in(path.clone(), target, w, cx));
        })
    };
    let p = path.to_path_buf();
    menu.item(open(s::OPEN_HERE.get(), tools::Target::Here))
        .item(open(s::OPEN_NEW_TAB.get(), tools::Target::NewTab))
        .item(open(s::OPEN_NEW_WINDOW.get(), tools::Target::NewWindow))
        .separator()
        .item(
            PopupMenuItem::new(if pinned { s::UNPIN } else { s::PIN }).on_click({
                let p = p.clone();
                move |_, _, cx| app_state::update_settings(cx, |s| s.toggle_pin(&p))
            }),
        )
        .item(PopupMenuItem::new(s::ALIAS_MENU).on_click({
            let (weak, p) = (weak.clone(), p.clone());
            move |_, w, cx| {
                let _ = weak.update(cx, |t, cx| t.ask_alias_of(p.clone(), w, cx));
            }
        }))
        .when(listed, |menu| {
            menu.item(
                PopupMenuItem::new(s::RECENT_FORGET).on_click(move |_, _, cx| {
                    app_state::update_settings(cx, |s| s.forget_recent(&p));
                }),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::{STEPS, next_step, swatch};

    #[test]
    fn steps_run_one_to_three_then_finish() {
        assert_eq!(next_step(0), Some(1));
        assert_eq!(next_step(1), Some(2));
        assert_eq!(next_step(STEPS - 1), None);
    }

    #[test]
    fn every_theme_has_a_preview() {
        let json = crate::ui::app_state::THEMES;
        for name in ["Git-eze Dark", "Git-eze Light", "Midnight", "Paper"] {
            let sw = swatch(json, name).unwrap_or_else(|| panic!("{name}"));
            assert!(sw.background.starts_with('#'));
        }
        assert_eq!(swatch(json, "No such theme"), None);
    }
}
