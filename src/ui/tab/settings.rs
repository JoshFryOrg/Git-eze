//! The Settings page (phase S3): a search box over a side list of groups (General, Appearance,
//! Accounts, Repository, Advanced) with the chosen group's settings beside it. Each setting is
//! one row: a short label, an optional muted hint, and its control on the right. What it holds
//! and the search over it are pure, in `ui::settings_index`. Paths and internals sit behind
//! "Details" and "More options", closed by default.

use std::rc::Rc;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_kit::component::{Disableable as _, Selectable as _};

/// A searchable list of the installed fonts, "The theme's own" first.
type FontSelect = Entity<SelectState<SearchableVec<String>>>;

use super::branches::error_text;
use super::*;
use crate::app::settings::ThemeChoice;
use crate::git::branch_ops::PullMode;
use crate::git::lfs;
use crate::ui::icons;
use crate::ui::settings_index::{self as index, Group, Item};
use crate::ui::toolbar::pointer;
use crate::ui::zoom::px;
mod ai_key;
mod more;
mod terminal;

/// The choices for background fetching, in minutes (0 is never).
const FETCH_CHOICES: [u32; 6] = [0, 1, 2, 5, 15, 30];

/// The open Settings page: its fields, the chosen group, and which disclosures are open.
pub(super) struct SettingsPage {
    git: Entity<InputState>,
    gh: Entity<InputState>,
    glab: Entity<InputState>,
    az: Entity<InputState>,
    tea: Entity<InputState>,
    ui_font: FontSelect,
    mono_font: FontSelect,
    pr_base: Entity<InputState>,
    forge_hosts: Entity<InputState>,
    search: Entity<InputState>,
    group: Group,
    programs_open: bool,
    licences_open: bool,
    /// The component whose licence text shows beside the list.
    licence_pick: usize,
    licence_search: Entity<InputState>,
    repo_more_open: bool,
    repo_details_open: bool,
    pub(super) ai_more_open: bool,
    ai_diy_open: bool,
    /// The shells on this computer when the page opened, for the terminal.
    shells: Vec<PathBuf>,
    /// The content's scroll position, kept on the page rather than in the frame's element state
    /// so a click that re-renders it never sends it back to the top.
    scroll: ScrollHandle,
    _subs: Vec<Subscription>,
}

/// A font dropdown: searchable, as wide as a text field.
fn font_picker(sel: &FontSelect) -> AnyElement {
    div()
        .w(px(crate::ui::layout::SETTING_FIELD_W))
        .child(Select::new(sel).menu_width(px(crate::ui::layout::SETTING_FIELD_W)))
        .into_any_element()
}

/// A text field with its saved value and a placeholder.
fn field(
    value: String,
    hint: &'static str,
    window: &mut Window,
    cx: &mut Context<Tab>,
) -> Entity<InputState> {
    cx.new(|cx| {
        let mut i = InputState::new(window, cx).placeholder(hint);
        i.set_value(value, window, cx);
        i
    })
}

/// A settings switch (`ui::button::switch`) that changes one setting.
fn switch(id: &'static str, on: bool, f: fn(&mut crate::app::settings::Settings)) -> AnyElement {
    crate::ui::button::switch(id, on)
        .on_click(move |_, _, cx| app_state::update_settings(cx, f))
        .into_any_element()
}

/// One choice in a select: its words, whether it is the current one, and what picking it does.
type Choice = (SharedString, bool, Rc<dyn Fn(&mut App)>);

/// A small button showing the current choice, opening a menu of the others.
/// The repositories folder: none, the one chosen, or choosing another.
fn repos_folder_select(chosen: Option<&std::path::Path>) -> AnyElement {
    let mut choices: Vec<Choice> = vec![(
        s::SET_REPOS_FOLDER_NONE.into(),
        chosen.is_none(),
        Rc::new(|cx| app_state::set_repos_folder(None, cx)),
    )];
    if let Some(folder) = chosen {
        choices.push((folder.display().to_string().into(), true, Rc::new(|_| {})));
    }
    choices.push((
        s::SET_REPOS_FOLDER_CHOOSE.into(),
        false,
        Rc::new(app_state::choose_repos_folder),
    ));
    select("set-repos-folder", choices)
}

fn select(id: &'static str, choices: Vec<Choice>) -> AnyElement {
    let current = choices
        .iter()
        .find(|c| c.1)
        .map(|c| c.0.clone())
        .unwrap_or_default();
    let choices = Rc::new(choices);
    pointer(
        crate::ui::button::secondary(id, crate::ui::button::Size::Small)
            .label(format!("{current} \u{25be}"))
            .dropdown_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                let mut menu = menu;
                for (label, on, f) in choices.iter() {
                    let f = f.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(*on)
                            .on_click(move |_, _, cx| f(cx)),
                    );
                }
                menu
            })),
        true,
    )
    .into_any_element()
}

/// A setting's row: label and optional hint on the left, the control on the right.
fn setting_row(
    item: Item,
    label: &'static str,
    hint: Option<SharedString>,
    control: impl IntoElement,
    theme: &gpui_kit::component::Theme,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .py_2()
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(clip(SharedString::from(format!("set-l-{item:?}")), label))
                .when_some(hint, |d, h| {
                    d.child(
                        clip(SharedString::from(format!("set-h-{item:?}")), h)
                            .text_xs()
                            .text_color(theme.muted_foreground),
                    )
                }),
        )
        .child(div().flex_none().child(control))
}

impl Tab {
    pub(super) fn open_settings_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings_at(Group::General, window, cx);
    }

    pub(super) fn open_git_login_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings_at(Group::Repository, window, cx);
        if let Some(page) = self.settings_page.as_mut() {
            page.repo_more_open = true;
        }
        cx.notify();
    }

    /// Opens Settings at `group` (the toolbar's Repo opens it at Repository), or moves an open
    /// page there.
    pub(super) fn open_settings_at(
        &mut self,
        group: Group,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.accounts_info = Default::default();
        self.read_accounts_info(cx);
        self.read_ai_status(cx);
        if self.repo.is_some() {
            self.load_repo_page(cx);
        }
        self.updates_page = None;
        self.palette = None;
        self.sheet = false;
        if let Some(p) = self.settings_page.as_mut() {
            p.group = group;
            let search = p.search.clone();
            search.update(cx, |i, cx| {
                i.set_value("", window, cx);
                i.focus(window, cx)
            });
            cx.notify();
            return;
        }
        let st = self.settings.clone();
        let path = |p: &Option<PathBuf>| {
            p.as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        };
        let git = field(path(&st.git_path), s::SET_GIT_HINT.get(), window, cx);
        let gh = field(path(&st.gh_path), s::SET_GH_HINT.get(), window, cx);
        let glab = field(path(&st.glab_path), s::SET_GLAB_HINT.get(), window, cx);
        let az = field(path(&st.az_path), s::SET_AZ_HINT.get(), window, cx);
        let tea = field(path(&st.tea_path), s::SET_TEA_HINT.get(), window, cx);
        // Every font the system has, once each, in order; the theme's own first.
        let mut fonts: Vec<String> = window.text_system().all_font_names();
        fonts.sort_by_key(|f| f.to_lowercase());
        fonts.dedup();
        let fonts: Vec<String> = std::iter::once(s::SET_FONT_HINT.to_string())
            .chain(fonts)
            .collect();
        let font_select = |chosen: &Option<String>, window: &mut Window, cx: &mut Context<Tab>| {
            let fonts = fonts.clone();
            let at = chosen
                .as_ref()
                .and_then(|c| fonts.iter().position(|f| f == c))
                .unwrap_or(0);
            cx.new(|cx| {
                SelectState::new(
                    SearchableVec::new(fonts),
                    Some(gpui_kit::component::IndexPath::new(at)),
                    window,
                    cx,
                )
                .searchable(true)
            })
        };
        let ui_font = font_select(&st.ui_font, window, cx);
        let mono_font = font_select(&st.mono_font, window, cx);
        let pr_base = field(
            st.default_pr_base.clone().unwrap_or_default(),
            s::SET_PR_BASE_HINT.get(),
            window,
            cx,
        );
        let forge_hosts = field(
            crate::forge::format_host_overrides(&st.forge_hosts),
            s::SET_FORGE_HOSTS_HINT.get(),
            window,
            cx,
        );
        let search = field(String::new(), s::SET_SEARCH.get(), window, cx);
        let licence_search = field(String::new(), s::LICENCES_SEARCH.get(), window, cx);
        // Text fields save when the user leaves them or presses Enter; no Save button.
        let mut subs: Vec<Subscription> = [&git, &gh, &glab, &az, &tea, &pr_base, &forge_hosts]
            .into_iter()
            .map(|f| {
                cx.subscribe_in(f, window, |this, _, ev: &InputEvent, _, cx| {
                    if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        this.save_settings_page(cx);
                    }
                })
            })
            .collect();
        // A font saves as soon as it is picked.
        for (sel, mono) in [(&ui_font, false), (&mono_font, true)] {
            subs.push(cx.subscribe_in(
                sel,
                window,
                move |_, _, ev: &SelectEvent<SearchableVec<String>>, _, cx| {
                    let SelectEvent::Confirm(Some(v)) = ev else {
                        return;
                    };
                    let v = (v.as_str() != s::SET_FONT_HINT.get()).then(|| v.clone());
                    app_state::update_settings(cx, move |s| {
                        if mono {
                            s.mono_font = v;
                        } else {
                            s.ui_font = v;
                        }
                    });
                },
            ));
        }
        subs.push(
            cx.subscribe_in(&licence_search, window, |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }),
        );
        subs.push(
            cx.subscribe_in(&search, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    if let Some(p) = this.settings_page.as_ref() {
                        p.scroll.set_offset(point(px(0.), px(0.)));
                    }
                    cx.notify();
                }
            }),
        );
        search.update(cx, |i, cx| i.focus(window, cx));
        self.settings_page = Some(SettingsPage {
            git,
            gh,
            glab,
            az,
            tea,
            ui_font,
            mono_font,
            pr_base,
            forge_hosts,
            search,
            group,
            programs_open: st.custom_programs(),
            licences_open: false,
            licence_pick: 0,
            licence_search,
            repo_more_open: false,
            repo_details_open: false,
            ai_more_open: false,
            ai_diy_open: false,
            shells: terminal::shells(),
            scroll: ScrollHandle::new(),
            _subs: subs,
        });
        cx.notify();
    }

    fn close_settings_page(&mut self, cx: &mut Context<Self>) {
        self.save_settings_page(cx);
        self.settings_page = None;
        self.repo_page = None;
        cx.notify();
    }

    /// Shows the next (or previous) group, clearing the search (Alt+Down / Alt+Up).
    pub(super) fn step_settings_group(
        &mut self,
        down: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(g) = self.settings_page.as_ref().map(|p| p.group.step(down)) {
            self.show_settings_group(g, window, cx);
        }
    }

    fn show_settings_group(&mut self, group: Group, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.settings_page.as_mut() else {
            return;
        };
        if p.group != group {
            p.scroll.set_offset(point(px(0.), px(0.)));
        }
        p.group = group;
        let search = p.search.clone();
        search.update(cx, |i, cx| i.set_value("", window, cx));
        cx.notify();
    }

    /// Puts the keyboard in the search box (Ctrl+F on the page).
    pub(super) fn focus_settings_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.settings_page.as_ref() {
            let search = p.search.clone();
            search.update(cx, |i, cx| i.focus(window, cx));
        }
    }

    /// Saves the page's text fields (switches and selects save as they are pressed).
    fn save_settings_page(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.settings_page.as_ref() else {
            return;
        };
        let text = |i: &Entity<InputState>| i.read(cx).value().trim().to_string();
        let opt = |t: String| (!t.is_empty()).then_some(t);
        let glab = opt(text(&page.glab)).map(PathBuf::from);
        let az = opt(text(&page.az)).map(PathBuf::from);
        let tea = opt(text(&page.tea)).map(PathBuf::from);
        let (git, gh, base) = (
            opt(text(&page.git)).map(PathBuf::from),
            opt(text(&page.gh)).map(PathBuf::from),
            opt(text(&page.pr_base)),
        );
        // Unreadable parts are dropped; the field then shows what was kept.
        let (hosts, _bad) = crate::forge::parse_host_overrides(&text(&page.forge_hosts));
        let st = &self.settings;
        if st.git_path == git
            && st.gh_path == gh
            && st.glab_path == glab
            && st.az_path == az
            && st.tea_path == tea
            && st.default_pr_base == base
            && st.forge_hosts == hosts
        {
            return;
        }
        app_state::update_settings(cx, move |s| {
            s.git_path = git;
            s.gh_path = gh;
            s.glab_path = glab;
            s.az_path = az;
            s.tea_path = tea;
            s.default_pr_base = base;
            s.forge_hosts = hosts;
        });
        cx.notify();
    }

    pub(super) fn render_settings_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(page) = self.settings_page.as_ref() else {
            return div().into_any_element();
        };
        let query = page.search.read(cx).value().trim().to_string();
        let (group, scroll, search) = (page.group, page.scroll.clone(), page.search.clone());
        let heading = |t: &'static str| {
            div()
                .pt_1()
                .pb_1()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .child(t)
        };
        let muted = |t: &'static str| div().py_2().text_color(theme.muted_foreground).child(t);
        let mut content = div().flex().flex_col().max_w(px(760.));
        if query.is_empty() {
            let rows: Vec<AnyElement> = index::items_in(group)
                .into_iter()
                .filter_map(|i| self.render_setting(i, false, cx))
                .collect();
            content = content.child(heading(group.label()));
            if rows.is_empty() && group == Group::Repository {
                content = content.child(muted(s::SET_NO_REPO.get()));
            }
            content = content.children(rows);
        } else {
            let mut last = None;
            for (g, item) in index::filter(&query) {
                let Some(el) = self.render_setting(item, true, cx) else {
                    continue;
                };
                if last != Some(g) {
                    content = content.child(crate::ui::pattern::heading(g.label()));
                    last = Some(g);
                }
                content = content.child(el);
            }
            if last.is_none() {
                content = content.child(muted(s::SET_NO_MATCH.get()));
            }
        }
        // Scrolls when a short window or an open terminal leaves too little room for all of them.
        let side = div()
            .id("settings-groups")
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(180.))
            .gap_1()
            .p_2()
            .border_r_1()
            .border_color(theme.border)
            .children(Group::ALL.iter().map(|&g| {
                pointer(
                    crate::ui::button::ghost(
                        SharedString::from(format!("set-group-{g:?}")),
                        crate::ui::button::Size::Regular,
                    )
                    .selected(query.is_empty() && g == group)
                    // A filling child rather than `.label()`: the kit centres a label, and a
                    // list of pages reads down a left edge.
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(g.label()),
                    )
                    .w_full()
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.show_settings_group(g, w, cx)),
                    ),
                    true,
                )
            }));
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .flex_none()
                    .child(s::CMD_SETTINGS),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .max_w(px(420.))
                    .child(Input::new(&search).cleanable(true)),
            )
            .child(div().flex_1())
            .child(pointer(
                crate::ui::button::icon("set-close", crate::ui::icons::CLOSE, s::CLOSE, false)
                    .on_click(cx.listener(|this, _, _, cx| this.close_settings_page(cx))),
                true,
            ));
        let body = div()
            .id("settings-page")
            .size_full()
            .track_scroll(&scroll)
            .overflow_y_scroll()
            .px_4()
            .py_3()
            .child(content);
        div()
            .key_context("Settings")
            .on_action(cx.listener(|this, _: &SettingsNextGroup, w, cx| {
                this.step_settings_group(true, w, cx)
            }))
            .on_action(cx.listener(|this, _: &SettingsPrevGroup, w, cx| {
                this.step_settings_group(false, w, cx)
            }))
            .on_action(
                cx.listener(|this, _: &SettingsSearch, w, cx| this.focus_settings_search(w, cx)),
            )
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div().flex_1().min_h_0().flex().child(side).child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(body)
                        .vertical_scrollbar(&scroll),
                ),
            )
            .into_any_element()
    }

    /// One setting, or `None` where it does not apply (no repository, LFS not used).
    fn render_setting(
        &self,
        item: Item,
        searching: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let st = self.settings.clone();
        let page = self.settings_page.as_ref()?;
        let row = |label: &'static str, hint: Option<SharedString>, control: AnyElement| {
            setting_row(item, label, hint, control, &theme)
        };
        let hint = |t: &'static str| Some(SharedString::from(t));
        let input = |i: &Entity<InputState>| {
            div()
                .w(px(crate::ui::layout::SETTING_FIELD_W))
                .child(Input::new(i).cleanable(true))
                .into_any_element()
        };
        let small = |id: SharedString, label: &'static str, enabled: bool| {
            crate::ui::button::secondary(id, crate::ui::button::Size::Small)
                .label(label)
                .disabled(!enabled)
        };
        let el = match item {
            Item::Pull => {
                let pick = |label: &'static str, m: PullMode| -> Choice {
                    (
                        label.into(),
                        st.pull_mode == m,
                        Rc::new(move |cx: &mut App| {
                            app_state::update_settings(cx, move |s| s.pull_mode = m)
                        }),
                    )
                };
                row(
                    s::SET_PULL.get(),
                    hint(s::SETH_PULL.get()),
                    select(
                        "set-pull",
                        vec![
                            pick(s::PULL_FF.get(), PullMode::FfIfPossible),
                            pick(s::PULL_FF_ONLY.get(), PullMode::FfOnly),
                            pick(s::PULL_REBASE.get(), PullMode::Rebase),
                        ],
                    ),
                )
            }
            Item::UpdateSubmodules => row(
                s::SET_SUBMODULES.get(),
                hint(s::SETH_SUBMODULES.get()),
                switch("set-submodules", st.update_submodules, |s| {
                    s.update_submodules = !s.update_submodules
                }),
            ),
            Item::Fetch => {
                let label = |m: u32| -> SharedString {
                    if m == 0 {
                        s::SET_FETCH_NEVER.into()
                    } else {
                        crate::msg!("set-fetch-every-minutes", minutes = m).into()
                    }
                };
                let now = st.background_fetch_minutes;
                let mut list: Vec<u32> = FETCH_CHOICES.to_vec();
                if !list.contains(&now) {
                    list.push(now);
                    list.sort_unstable();
                }
                let choices = list
                    .into_iter()
                    .map(|m| -> Choice {
                        (
                            label(m),
                            m == now,
                            Rc::new(move |cx: &mut App| {
                                app_state::update_settings(cx, move |s| {
                                    s.background_fetch_minutes = m
                                })
                            }),
                        )
                    })
                    .collect();
                row(
                    s::SET_FETCH.get(),
                    hint(s::SETH_FETCH.get()),
                    select("set-fetch", choices),
                )
            }
            Item::TerminalShell => row(
                s::SET_TERM_SHELL.get(),
                hint(s::SETH_TERM_SHELL.get()),
                terminal::shell_select(&page.shells, st.terminal_shell.as_deref()),
            ),
            Item::PrBase => row(s::SET_PR_BASE.get(), None, input(&page.pr_base)),
            Item::ForgeHosts => row(
                s::SET_FORGE_HOSTS.get(),
                hint(s::SETH_FORGE_HOSTS.get()),
                input(&page.forge_hosts),
            ),
            Item::RepoForges => {
                let text = self
                    .repo
                    .as_ref()
                    .map(|st| super::github::remote_forges_text(&st.remote_forges))
                    .unwrap_or_default();
                row(
                    s::SET_REPO_FORGES.get(),
                    Some(text.into()),
                    div().into_any_element(),
                )
            }
            Item::ReposFolder => row(
                s::SET_REPOS_FOLDER.get(),
                hint(s::SETH_REPOS_FOLDER.get()),
                repos_folder_select(st.repos_folder.as_deref()),
            ),
            Item::Restore => row(
                s::SET_RESTORE.get(),
                None,
                switch("set-restore", st.restore_session, |s| {
                    s.restore_session = !s.restore_session
                }),
            ),
            Item::Ai => row(
                s::SET_AI.get(),
                Some(
                    self.ai_status
                        .clone()
                        .map(SharedString::from)
                        .unwrap_or_else(|| s::SETH_AI.into()),
                ),
                switch("set-ai", st.ai.enabled, |s| s.ai.enabled = !s.ai.enabled),
            ),
            Item::AiMore => {
                let open = page.ai_more_open || searching;
                let mut col = div().flex().flex_col().child(self.disclosure(
                    "set-ai-more",
                    s::SET_MORE.get(),
                    open,
                    cx,
                    |p| p.ai_more_open = !p.ai_more_open,
                ));
                if open {
                    col = col.child(self.render_ai_more(cx));
                }
                col
            }
            Item::RepoAi => {
                let state = self.repo.as_ref()?;
                let root = state.repo.root.clone();
                let prefs = st.repo(&root).ai;
                let mut choices: Vec<Choice> = Vec::new();
                let r = root.clone();
                choices.push((
                    s::AI_REPO_DEFAULT.into(),
                    !prefs.off && prefs.profile.is_none(),
                    Rc::new(move |cx: &mut App| {
                        let r = r.clone();
                        app_state::update_settings(cx, move |s| {
                            s.update_repo(&r, |p| {
                                p.ai.off = false;
                                p.ai.profile = None;
                            })
                        })
                    }),
                ));
                let r = root.clone();
                choices.push((
                    s::AI_REPO_OFF.into(),
                    prefs.off,
                    Rc::new(move |cx: &mut App| {
                        let r = r.clone();
                        app_state::update_settings(cx, move |s| {
                            s.update_repo(&r, |p| p.ai.off = true)
                        })
                    }),
                ));
                if st.ai.profiles.len() > 1 {
                    for prof in st.ai.all_profiles() {
                        let (r, id) = (root.clone(), prof.id.clone());
                        choices.push((
                            prof.name.clone().into(),
                            !prefs.off && prefs.profile.as_deref() == Some(prof.id.as_str()),
                            Rc::new(move |cx: &mut App| {
                                let (r, id) = (r.clone(), id.clone());
                                app_state::update_settings(cx, move |s| {
                                    s.update_repo(&r, |p| {
                                        p.ai.off = false;
                                        p.ai.profile = Some(id);
                                    })
                                })
                            }),
                        ));
                    }
                }
                row(s::SET_REPO_AI.get(), None, select("set-repo-ai", choices))
            }
            Item::Theme => {
                let choices = ThemeChoice::ALL
                    .iter()
                    .map(|&c| -> Choice {
                        let label = match c {
                            ThemeChoice::Dark => s::THEME_DARK,
                            ThemeChoice::Light => s::THEME_LIGHT,
                            ThemeChoice::Midnight => s::THEME_MIDNIGHT,
                            ThemeChoice::Paper => s::THEME_PAPER,
                            ThemeChoice::System => s::THEME_SYSTEM,
                        };
                        (
                            label.into(),
                            st.theme == c,
                            Rc::new(move |cx: &mut App| {
                                app_state::update_settings(cx, move |s| s.theme = c)
                            }),
                        )
                    })
                    .collect();
                row(s::SET_THEME.get(), None, select("set-theme", choices))
            }
            Item::Scale => row(
                s::SET_SCALE.get(),
                None,
                super::tools::scale_controls(st.scale(), "set").into_any_element(),
            ),
            Item::UiFont => row(s::SET_UI_FONT.get(), None, font_picker(&page.ui_font)),
            Item::MonoFont => row(s::SET_MONO_FONT.get(), None, font_picker(&page.mono_font)),
            Item::Unusual => row(
                s::SET_UNUSUAL.get(),
                hint(s::SETH_UNUSUAL.get()),
                switch("set-unusual", st.show_unusual_chars, |s| {
                    s.show_unusual_chars = !s.show_unusual_chars
                }),
            ),
            Item::Avatars => row(
                s::SET_AVATARS.get(),
                hint(s::SETH_AVATARS.get()),
                switch("set-avatars", !st.no_avatars, |s| {
                    s.no_avatars = !s.no_avatars
                }),
            ),
            Item::BodyPictures => row(
                s::SET_BODY_PICTURES.get(),
                hint(s::SETH_BODY_PICTURES.get()),
                switch("set-body-pictures", !st.no_body_pictures, |s| {
                    s.no_body_pictures = !s.no_body_pictures
                }),
            ),
            Item::OsNotes => row(
                s::SET_OS_NOTES.get(),
                hint(s::SETH_OS_NOTES.get()),
                switch("set-os-notes", st.os_notifications, |s| {
                    s.os_notifications = !s.os_notifications
                }),
            ),
            Item::AccountList => div().py_2().child(self.render_accounts_settings(cx)),
            Item::UpdateCheck => row(
                s::SET_UPDATE_CHECK.get(),
                None,
                switch("set-updates", !st.no_update_check, |s| {
                    s.no_update_check = !s.no_update_check
                }),
            ),
            Item::AutoCommitGraph => row(
                s::SET_AUTO_COMMIT_GRAPH.get(),
                hint(s::SETH_AUTO_CG.get()),
                switch("set-auto-cg", st.auto_commit_graph, |s| {
                    s.auto_commit_graph = !s.auto_commit_graph
                }),
            ),
            Item::Backups => {
                let can = self.repo.is_some() && !self.busy;
                let control = pointer(
                    crate::ui::button::danger("set-backups-clear", crate::ui::button::Size::Small)
                        .label(s::BACKUPS_CLEAR)
                        .disabled(!can)
                        .on_click(cx.listener(|this, _, w, cx| this.confirm_clear_backups(w, cx))),
                    can,
                );
                row(
                    s::SET_BACKUPS.get(),
                    hint(s::SETH_BACKUPS.get()),
                    control.into_any_element(),
                )
            }
            Item::PrivateRefs => row(
                s::SET_PRIVATE_REFS.get(),
                hint(s::SETH_PRIVATE_REFS.get()),
                switch("set-private", st.show_private_refs, |s| {
                    s.show_private_refs = !s.show_private_refs
                }),
            ),
            Item::TerminalsFollow => row(
                s::SET_TERMINALS_FOLLOW.get(),
                hint(s::SETH_TERMINALS_FOLLOW.get()),
                switch("set-terminals-follow", st.terminals_follow_account, |s| {
                    s.terminals_follow_account = !s.terminals_follow_account
                }),
            ),
            Item::Josh => {
                let state = self.repo.as_ref()?;
                let control = if state.josh.program.is_some() {
                    div()
                        .text_color(theme.muted_foreground)
                        .child(s::SET_INSTALLED)
                        .into_any_element()
                } else {
                    pointer(
                        small("set-josh-install".into(), s::JOSH_INSTALL.get(), true)
                            .on_click(cx.listener(|this, _, w, cx| this.install_josh(w, cx))),
                        true,
                    )
                    .into_any_element()
                };
                row(s::SET_JOSH.get(), hint(s::SETH_JOSH.get()), control)
            }
            Item::About => row(
                s::SET_ABOUT.get(),
                hint(s::SETH_ABOUT.get()),
                div()
                    .text_color(theme.muted_foreground)
                    .child(env!("CARGO_PKG_VERSION"))
                    .into_any_element(),
            ),
            Item::Licences => {
                let open = page.licences_open;
                let toggle = self.disclosure("set-licences", s::SET_SHOW.get(), open, cx, |p| {
                    p.licences_open = !p.licences_open
                });
                let mut col = div().flex().flex_col().gap_2().child(row(
                    s::SET_LICENCES.get(),
                    hint(s::SETH_LICENCES.get()),
                    toggle,
                ));
                if open {
                    col = col.child(self.render_licences(page, cx));
                }
                col
            }
            Item::Programs => {
                let open = page.programs_open;
                let custom = st.custom_programs();
                let toggle = self.disclosure(
                    "set-programs-details",
                    s::SET_DETAILS.get(),
                    open,
                    cx,
                    |p| p.programs_open = !p.programs_open,
                );
                let mut col = div().flex().flex_col().child(row(
                    s::SET_PROGRAMS.get(),
                    hint(if custom {
                        s::SETH_PROGRAMS_CUSTOM.get()
                    } else {
                        s::SETH_PROGRAMS.get()
                    }),
                    toggle,
                ));
                if open {
                    let sub = |label: &'static str, i: &Entity<InputState>| {
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .py_1()
                            .pl_4()
                            .child(div().flex_1().min_w_0().child(label))
                            .child(input(i))
                    };
                    col = col
                        .child(sub(s::SET_GIT.get(), &page.git))
                        .child(sub(s::SET_GH.get(), &page.gh))
                        .child(sub(s::SET_GLAB.get(), &page.glab))
                        .child(sub(s::SET_AZ.get(), &page.az))
                        .child(sub(s::SET_TEA.get(), &page.tea));
                }
                col
            }
            Item::Identity => {
                self.repo.as_ref()?;
                let rp = self.repo_page.as_ref()?;
                let si = rp.signin.clone().unwrap_or_default();
                let ident = match (&si.user_name, &si.user_email) {
                    (None, None) => s::ACCT_IDENTITY_GLOBAL.to_string(),
                    (n, e) => format!(
                        "{} <{}>",
                        n.clone().unwrap_or_default(),
                        e.clone().unwrap_or_default()
                    ),
                };
                row(
                    s::ACCT_IDENTITY.get(),
                    Some(ident.into()),
                    pointer(
                        small("set-ident".into(), s::SET_CHANGE.get(), !self.busy)
                            .on_click(cx.listener(|this, _, w, cx| this.prompt_identity(w, cx))),
                        !self.busy,
                    )
                    .into_any_element(),
                )
            }
            Item::Signin => {
                self.repo.as_ref()?;
                let rp = self.repo_page.as_ref()?;
                let none = rp.accounts.as_ref().is_some_and(|l| l.is_empty());
                let who: SharedString = if none {
                    s::ACCTS_NONE.into()
                } else {
                    match self.shown_gh_account(cx) {
                        Some(a) => format!("@{}", a.login).into(),
                        None => s::ACCT_DEFAULT.into(),
                    }
                };
                let control = if none {
                    pointer(
                        small("set-signin".into(), s::SET_SIGN_IN.get(), true)
                            .on_click(cx.listener(|this, _, w, cx| this.open_sign_in(None, w, cx))),
                        true,
                    )
                } else {
                    pointer(
                        small("set-signin".into(), s::SET_CHANGE.get(), true).on_click(
                            cx.listener(|this, _, w, cx| this.open_account_switcher(w, cx)),
                        ),
                        true,
                    )
                };
                row(s::ACCT_GITHUB.get(), Some(who), control.into_any_element())
            }
            Item::Lfs => {
                let state = self.repo.as_ref()?;
                let rp = self.repo_page.as_ref()?;
                let l = &state.lfs;
                if !l.used {
                    return None;
                }
                let can = !(self.busy || l.version.is_none() || state.repo.bare);
                row(
                    s::RS_LFS.get(),
                    Some(
                        crate::msg!(
                            "set-lfs-files-size",
                            count = l.files.len(),
                            size = rp.store_bytes.map_or("…".into(), lfs::human_size)
                        )
                        .into(),
                    ),
                    pointer(
                        small("set-lfs-pull".into(), s::SET_DOWNLOAD_LFS.get(), can).on_click(
                            cx.listener(|this, _, w, cx| {
                                this.run_long(s::LFS_DOWNLOADING, w, cx, move |r, p| async move {
                                    let (r, p) = (&r, &p);
                                    r.lfs_pull(p).await
                                })
                            }),
                        ),
                        can,
                    )
                    .into_any_element(),
                )
            }
            Item::RepoMore => {
                self.repo.as_ref()?;
                self.repo_page.as_ref()?;
                let open = page.repo_more_open || searching;
                let mut col = div().flex().flex_col().pt_2().child(self.disclosure(
                    "set-repo-more",
                    s::SET_MORE.get(),
                    open,
                    cx,
                    |p| p.repo_more_open = !p.repo_more_open,
                ));
                if open {
                    col = col.child(self.render_repo_more(cx));
                }
                col
            }
        };
        Some(el.into_any_element())
    }
}
