//! The toolbar and its More menu.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    pub(in crate::ui::tab) fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let close_stack = Self::closes_label_stack(cx);
        let theme = cx.theme();
        let mut title = s::APP_NAME.to_string();
        let mut branch = None;
        if let Some(state) = &self.repo {
            title = self.tab_names(cx).0;
            if let Some(st) = &state.status {
                // The ahead and behind counts are on Push and Pull (maintainer, 2026-12-18).
                branch = Some(
                    st.branch
                        .head
                        .clone()
                        .unwrap_or_else(|| s::DETACHED.to_string()),
                );
            }
        }
        // A soft shade on an edge while buttons are hidden past it.
        let off = -f32::from(self.toolbar_h.offset().x);
        let max = f32::from(self.toolbar_h.max_offset().x);
        let shades = crate::ui::edges::shades(off > 0.5, off < max - 0.5, theme);
        let bar = div()
            .id("toolbar")
            .on_hover(close_stack)
            // At high zoom even the icon-only toolbar is wider than the window: it scrolls
            // sideways rather than pushing Settings past the edge.
            .overflow_x_scroll()
            .track_scroll(&self.toolbar_h)
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .h(px(crate::ui::toolbar::bar_height(self.narrow)))
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.title_bar)
            .child(
                div()
                    .id("repo-switch")
                    .flex_shrink(1.)
                    .min_w(px(48.))
                    .max_w(px(220.))
                    .px_1()
                    .radius_box()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.list_hover))
                    // The repository picker's visible way in: the name with a caret, the
                    // tooltip naming the shortcut.
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        crate::ui::labels::clip_with_tip(
                            "repo-title",
                            title.clone(),
                            format!(
                                "{}\n{}",
                                self.tab_title(cx),
                                crate::ui::keymap::tip_with_keys("switch-repo")
                            ),
                        )
                        .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        icons::inline(icons::MENU_CARET)
                            .flex_none()
                            .text_color(theme.muted_foreground),
                    )
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.open_palette(tools::PaletteKind::Repos, w, cx)
                    })),
            )
            .children(
                self.switching_to()
                    .map(String::from)
                    .or(branch)
                    .map(|b| self.render_branch_switch(b, cx)),
            )
            .when(self.repo.is_some(), |d| {
                d.child(self.render_history_buttons(cx))
                    .child(crate::ui::toolbar::separator(cx))
                    .child(self.render_remote_buttons(cx))
                    .children(self.render_checks_button(cx))
            })
            // What is running: always here, in the bar's free room (maintainer, 2026-12-22).
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .justify_center()
                    .px_3()
                    .children(self.activity_status(cx)),
            )
            .when(self.narrow, |d| d.child(self.render_more_menu(cx)))
            .when(!self.narrow, |d| d.child(self.render_open_button(cx)))
            .when(
                cx.global::<app_state::AppState>().settings.scale() != 100,
                |d| {
                    d.child(render_zoom_pill(
                        cx.global::<app_state::AppState>().settings.scale(),
                    ))
                },
            )
            .children(self.render_account_switcher(cx))
            .children(self.render_bell(cx))
            .child(self.render_updates_button(cx))
            .child(
                self.tool(
                    "app-settings",
                    crate::ui::icons::APP_SETTINGS,
                    s::SETTINGS_SHORT,
                )
                .tooltip(s::CMD_SETTINGS)
                .on_click(cx.listener(|this, _, w, cx| this.open_settings_page(w, cx))),
            )
            .when(!self.narrow && self.repo.is_some(), |d| {
                d.child(
                    self.tool("timeline", crate::ui::icons::TIMELINE, s::TB_TIMELINE)
                        .tooltip(s::CMD_TOGGLE_TIMELINE)
                        .selected(self.show_timeline)
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.on_toggle_timeline(&ToggleTimeline, w, cx)
                        })),
                )
            })
            .when(!self.narrow && self.repo.is_some(), |d| {
                d.child(
                    self.tool("terminal", crate::ui::icons::TERMINAL, s::TERM_TITLE)
                        .tooltip(crate::ui::keymap::tip_with_keys("toggle-terminal"))
                        .selected(self.terminal_shown())
                        .on_click(cx.listener(|this, _, w, cx| this.click_terminal(w, cx))),
                )
            })
            .when(!self.narrow, |d| {
                d.child(
                    self.tool("log", crate::ui::icons::COMMAND_LOG, s::TB_LOG)
                        .tooltip(if self.show_log {
                            s::HIDE_LOG
                        } else {
                            s::SHOW_LOG
                        })
                        .selected(self.show_log)
                        .on_click(
                            cx.listener(|this, _, w, cx| this.on_toggle_log(&ToggleLog, w, cx)),
                        ),
                )
            });
        div()
            .flex_none()
            .relative()
            .child(bar)
            .children(shades)
            .children(self.activity_line())
    }

    /// The branch you are on: a click opens the palette ready to pick another.
    fn render_branch_switch(&self, branch: String, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let tip = format!(
            "{branch}\n{}",
            crate::ui::keymap::tip_with_keys("switch-branch")
        );
        div()
            .id("branch-switch")
            .flex_shrink(1.)
            .min_w(px(48.))
            .max_w(px(260.))
            .px_1()
            .radius_box()
            .cursor_pointer()
            .text_color(theme.muted_foreground)
            .hover(|d| d.bg(theme.list_hover))
            .flex()
            .items_center()
            .gap_1()
            .child(crate::ui::labels::clip_with_tip(
                "branch-title",
                branch,
                tip,
            ))
            .child(icons::inline(icons::MENU_CARET).flex_none())
            .on_click(
                cx.listener(|this, _, w, cx| {
                    this.open_palette(tools::PaletteKind::Branches, w, cx)
                }),
            )
    }

    /// On a narrow window: Open, Clone (the wide Open button's menu order) and the command log
    /// in one menu at the end of the toolbar.
    pub(in crate::ui::tab) fn render_more_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::component::menu::DropdownMenu as _;
        let weak = cx.entity().downgrade();
        let log_label = if self.show_log {
            s::HIDE_LOG
        } else {
            s::SHOW_LOG
        };
        let height = px(crate::ui::toolbar::HEIGHT_NARROW);
        let has_repo = self.repo.is_some();
        // Icon-only, so the square ghost (a bordered button's label padding pushed the icon out
        // of sight), on the same soft pill as the toolbar items beside it.
        let button = crate::ui::button::ghost("toolbar-more", crate::ui::button::Size::Regular)
            .icon(crate::ui::icons::MORE)
            .tooltip(s::TOOLBAR_MORE)
            .h(height)
            .min_w(px(40.))
            .dropdown_menu_with_anchor(
                Anchor::TopRight,
                crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                    let item =
                        |label: &'static str,
                         icon: IconName,
                         f: fn(&mut Tab, &mut Window, &mut Context<Tab>)| {
                            let weak = weak.clone();
                            PopupMenuItem::new(label)
                                .icon(icon)
                                .on_click(move |_, w, cx| {
                                    let _ = weak.update(cx, |t, cx| f(t, w, cx));
                                })
                        };
                    let menu = if has_repo {
                        menu.item(item(
                            s::CMD_TOGGLE_TERMINAL.get(),
                            crate::ui::icons::TERMINAL,
                            |t, w, cx| t.click_terminal(w, cx),
                        ))
                    } else {
                        menu
                    };
                    menu.item(item(
                        s::OPEN_REPO.get(),
                        crate::ui::icons::OPEN_REPO,
                        |t, w, cx| t.on_open(&OpenRepo, w, cx),
                    ))
                    .item(item(
                        s::CLONE_MENU.get(),
                        crate::ui::icons::CLONE,
                        |t, w, cx| t.clone_dialog(w, cx),
                    ))
                    .item(item(
                        s::NEW_REPO_MENU.get(),
                        crate::ui::icons::NEW_REPO,
                        |t, w, cx| t.new_repo_dialog(w, cx),
                    ))
                    .item(item(
                        log_label.get(),
                        crate::ui::icons::COMMAND_LOG,
                        |t, w, cx| t.on_toggle_log(&ToggleLog, w, cx),
                    ))
                }),
            );
        div()
            .flex_none()
            .h(height)
            .radius_box()
            .overflow_hidden()
            .bg(cx.theme().secondary)
            .child(button)
    }
}
