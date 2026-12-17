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

/// The choices for background fetching, in minutes (0 is never).
const FETCH_CHOICES: [u32; 5] = [0, 5, 15, 30, 60];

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
    ai_more_open: bool,
    ai_diy_open: bool,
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
        let git = field(path(&st.git_path), s::SET_GIT_HINT, window, cx);
        let gh = field(path(&st.gh_path), s::SET_GH_HINT, window, cx);
        let glab = field(path(&st.glab_path), s::SET_GLAB_HINT, window, cx);
        let az = field(path(&st.az_path), s::SET_AZ_HINT, window, cx);
        let tea = field(path(&st.tea_path), s::SET_TEA_HINT, window, cx);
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
            s::SET_PR_BASE_HINT,
            window,
            cx,
        );
        let forge_hosts = field(
            crate::forge::format_host_overrides(&st.forge_hosts),
            s::SET_FORGE_HOSTS_HINT,
            window,
            cx,
        );
        let search = field(String::new(), s::SET_SEARCH, window, cx);
        let licence_search = field(String::new(), s::LICENCES_SEARCH, window, cx);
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
                    let v = (v != s::SET_FONT_HINT).then(|| v.clone());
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
                content = content.child(muted(s::SET_NO_REPO));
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
                content = content.child(muted(s::SET_NO_MATCH));
            }
        }
        let side = div()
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
                    s::SET_PULL,
                    hint(s::SETH_PULL),
                    select(
                        "set-pull",
                        vec![
                            pick(s::PULL_FF, PullMode::FfIfPossible),
                            pick(s::PULL_FF_ONLY, PullMode::FfOnly),
                            pick(s::PULL_REBASE, PullMode::Rebase),
                        ],
                    ),
                )
            }
            Item::Fetch => {
                let label = |m: u32| -> SharedString {
                    if m == 0 {
                        s::SET_FETCH_NEVER.into()
                    } else {
                        format!("{} {m} {}", s::SET_FETCH_EVERY, s::SET_FETCH_MINUTES).into()
                    }
                };
                let now = st.fetch_interval_minutes;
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
                                    s.fetch_interval_minutes = m
                                })
                            }),
                        )
                    })
                    .collect();
                row(
                    s::SET_FETCH,
                    hint(s::SETH_FETCH),
                    select("set-fetch", choices),
                )
            }
            Item::PrBase => row(s::SET_PR_BASE, None, input(&page.pr_base)),
            Item::ForgeHosts => row(
                s::SET_FORGE_HOSTS,
                hint(s::SETH_FORGE_HOSTS),
                input(&page.forge_hosts),
            ),
            Item::RepoForges => {
                let text = self
                    .repo
                    .as_ref()
                    .map(|st| super::github::remote_forges_text(&st.remote_forges))
                    .unwrap_or_default();
                row(
                    s::SET_REPO_FORGES,
                    Some(text.into()),
                    div().into_any_element(),
                )
            }
            Item::Restore => row(
                s::SET_RESTORE,
                None,
                switch("set-restore", st.restore_session, |s| {
                    s.restore_session = !s.restore_session
                }),
            ),
            Item::Ai => row(
                s::SET_AI,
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
                    s::SET_MORE,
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
                row(s::SET_REPO_AI, None, select("set-repo-ai", choices))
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
                row(s::SET_THEME, None, select("set-theme", choices))
            }
            Item::Scale => row(
                s::SET_SCALE,
                None,
                super::tools::scale_controls(st.scale(), "set").into_any_element(),
            ),
            Item::UiFont => row(s::SET_UI_FONT, None, font_picker(&page.ui_font)),
            Item::MonoFont => row(s::SET_MONO_FONT, None, font_picker(&page.mono_font)),
            Item::Unusual => row(
                s::SET_UNUSUAL,
                hint(s::SETH_UNUSUAL),
                switch("set-unusual", st.show_unusual_chars, |s| {
                    s.show_unusual_chars = !s.show_unusual_chars
                }),
            ),
            Item::Avatars => row(
                s::SET_AVATARS,
                hint(s::SETH_AVATARS),
                switch("set-avatars", !st.no_avatars, |s| {
                    s.no_avatars = !s.no_avatars
                }),
            ),
            Item::OsNotes => row(
                s::SET_OS_NOTES,
                hint(s::SETH_OS_NOTES),
                switch("set-os-notes", st.os_notifications, |s| {
                    s.os_notifications = !s.os_notifications
                }),
            ),
            Item::AccountList => div().py_2().child(self.render_accounts_settings(cx)),
            Item::UpdateCheck => row(
                s::SET_UPDATE_CHECK,
                None,
                switch("set-updates", !st.no_update_check, |s| {
                    s.no_update_check = !s.no_update_check
                }),
            ),
            Item::AutoCommitGraph => row(
                s::SET_AUTO_COMMIT_GRAPH,
                hint(s::SETH_AUTO_CG),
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
                    s::SET_BACKUPS,
                    hint(s::SETH_BACKUPS),
                    control.into_any_element(),
                )
            }
            Item::PrivateRefs => row(
                s::SET_PRIVATE_REFS,
                hint(s::SETH_PRIVATE_REFS),
                switch("set-private", st.show_private_refs, |s| {
                    s.show_private_refs = !s.show_private_refs
                }),
            ),
            Item::TerminalsFollow => row(
                s::SET_TERMINALS_FOLLOW,
                hint(s::SETH_TERMINALS_FOLLOW),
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
                        small("set-josh-install".into(), s::JOSH_INSTALL, true)
                            .on_click(cx.listener(|this, _, w, cx| this.install_josh(w, cx))),
                        true,
                    )
                    .into_any_element()
                };
                row(s::SET_JOSH, hint(s::SETH_JOSH), control)
            }
            Item::About => row(
                s::SET_ABOUT,
                hint(s::SETH_ABOUT),
                div()
                    .text_color(theme.muted_foreground)
                    .child(env!("CARGO_PKG_VERSION"))
                    .into_any_element(),
            ),
            Item::Licences => {
                let open = page.licences_open;
                let toggle = self.disclosure("set-licences", s::SET_SHOW, open, cx, |p| {
                    p.licences_open = !p.licences_open
                });
                let mut col = div().flex().flex_col().gap_2().child(row(
                    s::SET_LICENCES,
                    hint(s::SETH_LICENCES),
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
                let toggle =
                    self.disclosure("set-programs-details", s::SET_DETAILS, open, cx, |p| {
                        p.programs_open = !p.programs_open
                    });
                let mut col = div().flex().flex_col().child(row(
                    s::SET_PROGRAMS,
                    hint(if custom {
                        s::SETH_PROGRAMS_CUSTOM
                    } else {
                        s::SETH_PROGRAMS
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
                        .child(sub(s::SET_GIT, &page.git))
                        .child(sub(s::SET_GH, &page.gh))
                        .child(sub(s::SET_GLAB, &page.glab))
                        .child(sub(s::SET_AZ, &page.az))
                        .child(sub(s::SET_TEA, &page.tea));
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
                    s::ACCT_IDENTITY,
                    Some(ident.into()),
                    pointer(
                        small("set-ident".into(), s::SET_CHANGE, !self.busy)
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
                        small("set-signin".into(), s::SET_SIGN_IN, true)
                            .on_click(cx.listener(|this, _, w, cx| this.open_sign_in(None, w, cx))),
                        true,
                    )
                } else {
                    pointer(
                        small("set-signin".into(), s::SET_CHANGE, true).on_click(
                            cx.listener(|this, _, w, cx| this.open_account_switcher(w, cx)),
                        ),
                        true,
                    )
                };
                row(s::ACCT_GITHUB, Some(who), control.into_any_element())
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
                    s::RS_LFS,
                    Some(
                        format!(
                            "{} {}, {}",
                            l.files.len(),
                            s::SET_LFS_FILES,
                            rp.store_bytes.map_or("…".into(), lfs::human_size)
                        )
                        .into(),
                    ),
                    pointer(
                        small("set-lfs-pull".into(), s::SET_DOWNLOAD_LFS, can).on_click(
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
                    s::SET_MORE,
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

    /// AI assistance's "More options": message style, the default account, the repository
    /// folder opt-in (D4), another account (D5), and the manual steps behind "Do it yourself".
    fn render_ai_more(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let st = self.settings.clone();
        let page = self.settings_page.as_ref().expect("settings open");
        let row = |label: &'static str, hint: Option<SharedString>, c: AnyElement| {
            setting_row(Item::AiMore, label, hint, c, &theme)
        };
        let mut col = div().flex().flex_col().pl_4();
        col = col.child(row(
            s::SET_AI_CONVENTIONAL,
            Some(s::SETH_AI_CONVENTIONAL.into()),
            switch("set-ai-cc", st.ai.conventional_commits, |s| {
                s.ai.conventional_commits = !s.ai.conventional_commits
            }),
        ));
        let profiles = st.ai.all_profiles();
        if profiles.len() > 1 {
            let current = st.ai.default_choice().id;
            let choices = profiles
                .iter()
                .map(|p| -> Choice {
                    let id = p.id.clone();
                    (
                        p.name.clone().into(),
                        p.id == current,
                        Rc::new(move |cx: &mut App| {
                            let id = id.clone();
                            app_state::update_settings(cx, move |s| s.ai.default_profile = Some(id))
                        }),
                    )
                })
                .collect();
            col = col.child(row(
                s::SET_AI_PROFILE,
                None,
                select("set-ai-profile", choices),
            ));
        }
        let repo_folder = st.ai.default_choice().workdir == crate::ai::WorkdirPolicy::Repository;
        col = col.child(row(
            s::SET_AI_REPO_FOLDER,
            Some(s::SETH_AI_REPO_FOLDER.into()),
            switch("set-ai-folder", repo_folder, |s| {
                let id = s.ai.default_choice().id;
                if s.ai.profiles.is_empty() {
                    s.ai.profiles.push(crate::ai::Profile::default());
                }
                if let Some(p) = s.ai.profiles.iter_mut().find(|p| p.id == id) {
                    p.workdir = match p.workdir {
                        crate::ai::WorkdirPolicy::AppFolder => crate::ai::WorkdirPolicy::Repository,
                        crate::ai::WorkdirPolicy::Repository => crate::ai::WorkdirPolicy::AppFolder,
                    };
                }
            }),
        ));
        col = col.child(row(
            s::SET_AI_ADD,
            Some(s::SETH_AI_ADD.into()),
            div()
                .flex()
                .gap_2()
                .child(pointer(
                    crate::ui::button::secondary("set-ai-add", crate::ui::button::Size::Small)
                        .label(s::AI_ADD_BTN)
                        .on_click(cx.listener(|this, _, _, cx| this.ai_add_account(cx))),
                    true,
                ))
                .child(pointer(
                    crate::ui::button::ghost("set-ai-existing", crate::ui::button::Size::Small)
                        .label(s::AI_EXISTING_BTN)
                        .on_click(cx.listener(|this, _, w, cx| this.ai_use_folder(w, cx))),
                    true,
                ))
                .into_any_element(),
        ));
        // The manual commands: machinery, so behind a closed disclosure (simple by default).
        let open = page.ai_diy_open;
        col = col.child(div().pt_1().child(self.disclosure(
            "set-ai-diy",
            s::SET_AI_DIY,
            open,
            cx,
            |p| p.ai_diy_open = !p.ai_diy_open,
        )));
        if open {
            let folder = crate::app::settings::data_dir()
                .map(|d| crate::ai::accounts::next_dir(&d, crate::ai::ProviderKind::Claude))
                .unwrap_or_default();
            for (si, shell) in crate::ai::manual::Shell::for_this_os()
                .into_iter()
                .enumerate()
            {
                col = col.child(
                    div()
                        .pt_2()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(shell.label()),
                );
                for (i, step) in crate::ai::manual::steps(shell, &folder)
                    .into_iter()
                    .enumerate()
                {
                    let what = match step.kind {
                        crate::ai::manual::StepKind::CreateFolder => s::AI_STEP_CREATE,
                        crate::ai::manual::StepKind::PointClaude => s::AI_STEP_POINT,
                        crate::ai::manual::StepKind::SignIn => s::AI_STEP_SIGNIN,
                        crate::ai::manual::StepKind::Check => s::AI_STEP_CHECK,
                    };
                    let text = step.command.clone();
                    col = col.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .py_1()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(what),
                                    )
                                    .child(
                                        clip(
                                            SharedString::from(format!("ai-diy-{si}-{i}")),
                                            step.command,
                                        )
                                        .font_family(theme.mono_font_family.clone())
                                        .text_xs(),
                                    ),
                            )
                            .child(pointer(
                                crate::ui::button::ghost(
                                    SharedString::from(format!("ai-diy-copy-{si}-{i}")),
                                    crate::ui::button::Size::Small,
                                )
                                .label(s::AI_COPY)
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                                }),
                                true,
                            )),
                    );
                }
            }
            col = col.child(
                div()
                    .pt_1()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(s::AI_DOCS),
            );
        }
        col.into_any_element()
    }

    /// A small "Details" or "More options" button with a chevron, toggling `f` on the page.
    /// Settings, About: every component built in, one per row, and the chosen one's licence
    /// texts beside the list (maintainer, 2026-12-17: "individual components, rather than one
    /// long text field").
    fn render_licences(&self, page: &SettingsPage, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let all = crate::app::licences::all();
        let query = page.licence_search.read(cx).value().to_string();
        let shown = Rc::new(all.matching(&query));
        let pick = page.licence_pick;
        let row_h = px(super::row_height(cx.theme()));
        let list = {
            let shown = shown.clone();
            uniform_list(
                "licence-list",
                shown.len(),
                cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                    let theme = cx.theme().clone();
                    range
                        .map(|k| {
                            let i = shown[k];
                            let c = &all.components[i];
                            div()
                                .id(("licence", i))
                                .flex()
                                .items_center()
                                .gap_2()
                                .h(row_h)
                                .px_2()
                                .cursor_pointer()
                                .when(i == pick, |d| d.bg(theme.list_active))
                                .hover(|d| d.bg(theme.list_hover))
                                .child(
                                    crate::ui::labels::clip(
                                        ("licence-name", i),
                                        format!("{} {}", c.name, c.version),
                                    )
                                    .flex_1(),
                                )
                                .child(
                                    crate::ui::labels::clip(("licence-spdx", i), c.licence.clone())
                                        .flex_none()
                                        .max_w(px(130.))
                                        .text_xs()
                                        .text_color(theme.muted_foreground),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(p) = this.settings_page.as_mut() {
                                        p.licence_pick = i;
                                    }
                                    cx.notify();
                                }))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
        };
        let detail = all.components.get(pick).map(|c| {
            div()
                .id("licence-text")
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .overflow_y_scroll()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{} {}", c.name, c.version)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(format!("{} · {}", c.licence, c.authors)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(c.source.clone()),
                )
                .child(
                    div()
                        .pt_2()
                        .text_xs()
                        .font_family(theme.mono_font_family.clone())
                        .whitespace_normal()
                        .child(all.reflowed_text_of(c)),
                )
        });
        div()
            .flex()
            .h(px(crate::ui::layout::LICENCES_H))
            .border_1()
            .border_color(theme.border)
            .radius_box()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w(px(300.))
                    .flex_none()
                    .border_r_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .p_1()
                            .child(Input::new(&page.licence_search).cleanable(true)),
                    )
                    .child(list),
            )
            .children(detail)
            .into_any_element()
    }

    fn disclosure(
        &self,
        id: &'static str,
        label: &'static str,
        open: bool,
        cx: &mut Context<Self>,
        f: fn(&mut SettingsPage),
    ) -> AnyElement {
        pointer(
            crate::ui::button::ghost(id, crate::ui::button::Size::Small)
                .icon(if open {
                    icons::DISCLOSURE_OPEN
                } else {
                    icons::DISCLOSURE_CLOSED
                })
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(p) = this.settings_page.as_mut() {
                        f(p);
                    }
                    cx.notify();
                })),
            true,
        )
        .into_any_element()
    }

    /// The repository's "More options": the saved git login, LFS locks, folder views, the
    /// actions that undo or clear something (each confirmed), and a Details with the paths.
    fn render_repo_more(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = self.repo.as_ref().expect("repo open");
        let rp = self.repo_page.as_ref().expect("repo page read");
        let page = self.settings_page.as_ref().expect("settings open");
        let si = rp.signin.clone().unwrap_or_default();
        let chosen = self.settings.repo(&state.repo.root).gh_account;
        let l = &state.lfs;
        let busy = self.busy;
        let row = |item: Item, label: &'static str, hint: Option<SharedString>, c: AnyElement| {
            setting_row(item, label, hint, c, &theme)
        };
        let small = |id: &'static str, label: &'static str, enabled: bool| {
            crate::ui::button::secondary(id, crate::ui::button::Size::Small)
                .label(label)
                .disabled(!enabled)
        };
        let mut col = div().flex().flex_col().pl_4();

        // The saved git login this repository uses.
        match si.credential_url.clone() {
            None => {
                col = col.child(row(
                    Item::RepoMore,
                    s::ACCT_GIT_SIGNIN,
                    Some(s::ACCT_GIT_SSH.into()),
                    div().into_any_element(),
                ))
            }
            Some(url) => {
                let who = si
                    .username
                    .clone()
                    .unwrap_or_else(|| s::ACCT_GIT_NONE.into());
                col = col.child(row(
                    Item::RepoMore,
                    s::ACCT_GIT_SIGNIN,
                    Some(who.into()),
                    pointer(
                        small("set-git-login", s::SET_CHANGE, !busy).on_click(cx.listener(
                            move |this, _, w, cx| this.prompt_git_login(url.clone(), w, cx),
                        )),
                        !busy,
                    )
                    .into_any_element(),
                ));
            }
        }

        // LFS locks.
        if l.used {
            let summary: Option<SharedString> = match &l.locks {
                None => None,
                Some(Err(e)) => Some(format!("{} {e}", s::RS_LOCKS_ERROR).into()),
                Some(Ok(m)) if m.is_empty() => Some(s::RS_LOCKS_NONE.into()),
                Some(Ok(_)) => None,
            };
            col = col.child(row(
                Item::Lfs,
                s::RS_LOCKS,
                summary,
                pointer(
                    small("set-locks", s::RS_LOCKS_LOAD, true)
                        .on_click(cx.listener(|this, _, _, cx| this.read_lfs_locks(cx))),
                    true,
                )
                .into_any_element(),
            ));
            if let Some(Ok(m)) = &l.locks {
                let mut locks: Vec<_> = m.values().cloned().collect();
                locks.sort_by(|a, b| a.path.cmp(&b.path));
                for (i, lk) in locks.into_iter().enumerate() {
                    let who = if lk.ours {
                        s::LFS_LOCKED_BY_YOU.to_string()
                    } else {
                        format!("{} {}", s::LFS_LOCKED_BY, lk.owner)
                    };
                    col = col.child(
                        div()
                            .flex()
                            .gap_2()
                            .py_1()
                            .child(clip(("set-lock", i), lk.path.clone()).flex_1())
                            .child(
                                clip(("set-lock-who", i), who)
                                    .flex_none()
                                    .text_color(theme.muted_foreground),
                            ),
                    );
                }
            }
        }

        // Folder views, once josh is installed.
        if state.josh.program.is_some() {
            col = col.child(self.render_josh_section(cx));
        }

        // Actions that undo or clear something, each behind a confirmation.
        let customised = chosen.is_some()
            || si.username.is_some()
            || si.use_http_path
            || si.user_name.is_some()
            || si.user_email.is_some();
        let josh_data = state.josh.program.is_some() || !state.josh.views.is_empty();
        let in_view = state.josh.view.is_some();
        if l.used || customised || josh_data {
            let mut danger = div().flex().flex_wrap().gap_2().py_2();
            if l.used {
                let can = !(busy || l.version.is_none());
                danger = danger.child(pointer(
                    crate::ui::button::danger("set-lfs-prune", crate::ui::button::Size::Small)
                        .label(s::RS_LFS_PRUNE)
                        .disabled(!(can))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.confirm(
                                w,
                                cx,
                                s::RS_LFS_PRUNE_TITLE,
                                s::RS_LFS_PRUNE_BODY.into(),
                                s::RS_LFS_PRUNE,
                                |this, w, cx| {
                                    this.run_write(
                                        w,
                                        cx,
                                        move |r| async move {
                                            let r = &r;
                                            r.lfs_prune().await.map_err(|e| error_text(&e))
                                        },
                                        |this, _, cx| this.load_repo_page(cx),
                                    )
                                },
                            )
                        })),
                    can,
                ));
            }
            if customised {
                danger = danger.child(pointer(
                    crate::ui::button::danger("set-signin-clear", crate::ui::button::Size::Small)
                        .label(s::ACCT_CLEAR)
                        .disabled(!(!busy))
                        .on_click(cx.listener(|this, _, w, cx| this.clear_signin(w, cx))),
                    !busy,
                ));
            }
            if josh_data {
                let can = !(busy || in_view);
                danger = danger.child(pointer(
                    crate::ui::button::danger("set-josh-clear", crate::ui::button::Size::Small)
                        .label(s::JOSH_CLEAR)
                        .disabled(!(can))
                        .on_click(cx.listener(|this, _, w, cx| this.confirm_clear_josh(w, cx))),
                    can,
                ));
            }
            col = col
                .child(crate::ui::pattern::heading(s::SET_DANGER))
                .child(danger);
        }

        // Details: where things are on disk.
        let open = page.repo_details_open;
        col = col.child(div().pt_2().child(self.disclosure(
            "set-repo-details",
            s::SET_DETAILS,
            open,
            cx,
            |p| p.repo_details_open = !p.repo_details_open,
        )));
        if open {
            let line = |id: &'static str, k: &'static str, v: String| {
                div()
                    .flex()
                    .gap_3()
                    .py_1()
                    .pl_4()
                    .text_sm()
                    .child(div().w(px(140.)).flex_none().child(k))
                    .child(clip(id, v).flex_1().text_color(theme.muted_foreground))
            };
            col = col.child(line(
                "set-d-folder",
                s::SET_FOLDER,
                state.repo.root.display().to_string(),
            ));
            col = col.child(line(
                "set-d-format",
                s::RS_OBJECT_FORMAT,
                crate::ui::strings::object_format(&state.repo.format),
            ));
            if state.repo.bare {
                col = col.child(line("set-d-bare", s::RS_BARE, s::BARE_NO_WORK_TREE.into()));
            }
            if let Some(p) = &state.josh.program {
                let v = match &rp.josh_version {
                    Some(v) => format!("{} ({v})", p.display()),
                    None => p.display().to_string(),
                };
                col = col.child(line("set-d-josh", s::JOSH_PROGRAM, v));
            }
            if l.used {
                col = col.child(line(
                    "set-d-lfs",
                    s::RS_LFS_VERSION,
                    l.version.clone().unwrap_or_default(),
                ));
            }
        }
        col.into_any_element()
    }
}
