//! Settings' longer groups: AI, licences and the repository page.

use super::*;
use crate::ui::zoom::px;

impl Tab {
    /// AI assistance's "More options": message style, the default account, the repository
    /// folder opt-in (D4), another account (D5), and the manual steps behind "Do it yourself".
    pub(in crate::ui::tab) fn render_ai_more(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let st = self.settings.clone();
        let page = self.settings_page.as_ref().expect("settings open");
        let row = |label: &'static str, hint: Option<SharedString>, c: AnyElement| {
            setting_row(Item::AiMore, label, hint, c, &theme)
        };
        let mut col = div().flex().flex_col().pl_4();
        col = col.children(self.render_ai_choice(cx));
        col = col.child(row(
            s::SET_AI_CONVENTIONAL.get(),
            Some(s::SETH_AI_CONVENTIONAL.into()),
            switch("set-ai-cc", st.ai.conventional_commits, |s| {
                s.ai.conventional_commits = !s.ai.conventional_commits
            }),
        ));
        col = col.children(self.render_ai_key(cx));
        // Only Claude Code can be given the folder: a service is sent text, and Codex would have
        // no way to be kept from acting in it.
        let program = self.ai_provider(cx) == crate::ai::ProviderKind::Claude;
        let repo_folder = st.ai.default_choice().workdir == crate::ai::WorkdirPolicy::Repository;
        let folder_row = row(
            s::SET_AI_REPO_FOLDER.get(),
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
        );
        col = col.children(program.then_some(folder_row));
        col = col.child(row(
            s::SET_AI_ADD.get(),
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
            s::SET_AI_DIY.get(),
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

    /// "Who answers": the accounts and services set up, and Codex where it is installed.
    fn render_ai_choice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::ai::ProviderKind;
        let ai = &self.settings.ai;
        let mut profiles = ai.all_profiles();
        let now = self.ai_provider(cx);
        let codex = |p: &crate::ai::Profile| p.provider == ProviderKind::Codex;
        if self.ai_programs(cx).codex && !profiles.iter().any(codex) {
            profiles.push(crate::ai::Profile::codex());
        }
        if profiles.len() < 2 {
            return None;
        }
        let current = match now {
            ProviderKind::Codex => ProviderKind::Codex.id().to_string(),
            _ => ai.default_choice().id,
        };
        let weak = cx.entity().downgrade();
        let choices = profiles
            .into_iter()
            .map(|p| -> Choice {
                let (id, kind, weak) = (p.id.clone(), p.provider, weak.clone());
                let pick = move |cx: &mut App| {
                    let id = id.clone();
                    app_state::update_settings(cx, move |s| match kind {
                        ProviderKind::Codex => s.ai.use_provider(kind),
                        _ => {
                            if s.ai.profiles.is_empty() {
                                s.ai.profiles.push(crate::ai::Profile::default());
                            }
                            s.ai.default_profile = Some(id)
                        }
                    });
                    // The line above says who is signed in: now to another.
                    let _ = weak.update(cx, |t, cx| t.read_ai_status(cx));
                };
                (p.name.into(), p.id == current, Rc::new(pick))
            })
            .collect();
        let hint = Some(s::SETH_AI_PROFILE.into());
        let control = select("set-ai-profile", choices);
        let theme = cx.theme().clone();
        let row = setting_row(Item::AiMore, s::SET_AI_PROFILE.get(), hint, control, &theme);
        Some(row.into_any_element())
    }

    /// Who answers where a repository has no choice of its own.
    fn ai_provider(&self, cx: &App) -> crate::ai::ProviderKind {
        let any = crate::ai::RepoAi::default();
        match crate::ai::profile_found(&self.settings.ai, &any, self.ai_programs(cx)) {
            crate::ai::Resolved::Use { profile, .. } => profile.provider,
            crate::ai::Resolved::Off(_) => self.settings.ai.default_choice().provider,
        }
    }

    /// A small "Details" or "More options" button with a chevron, toggling `f` on the page.
    /// Settings, About: every component built in, one per row, and the chosen one's licence
    /// texts beside the list (maintainer, 2026-12-17: "individual components, rather than one
    /// long text field").
    pub(in crate::ui::tab) fn render_licences(
        &self,
        page: &SettingsPage,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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

    pub(in crate::ui::tab) fn disclosure(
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
    pub(in crate::ui::tab) fn render_repo_more(&self, cx: &mut Context<Self>) -> AnyElement {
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
                    s::ACCT_GIT_SIGNIN.get(),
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
                    s::ACCT_GIT_SIGNIN.get(),
                    Some(who.into()),
                    div()
                        .flex()
                        .gap_2()
                        .child(pointer(
                            small("set-git-login-in", s::GL_SIGN_IN.get(), !busy).on_click(
                                cx.listener(|this, _, w, cx| this.open_git_sign_in(w, cx)),
                            ),
                            !busy,
                        ))
                        .children(si.username.clone().map(|user| {
                            pointer(
                                small("set-git-login-forget", s::GL_FORGET.get(), !busy).on_click(
                                    cx.listener(move |this, _, w, cx| {
                                        this.forget_git_login(user.clone(), w, cx)
                                    }),
                                ),
                                !busy,
                            )
                        }))
                        .child(pointer(
                            small("set-git-login", s::SET_CHANGE.get(), !busy).on_click(
                                cx.listener(move |this, _, w, cx| {
                                    this.prompt_git_login(url.clone(), w, cx)
                                }),
                            ),
                            !busy,
                        ))
                        .into_any_element(),
                ));
            }
        }

        // LFS locks.
        if l.used {
            let summary: Option<SharedString> = match &l.locks {
                None => None,
                Some(Err(e)) => Some(crate::msg!("rs-locks-error-e", e).into()),
                Some(Ok(m)) if m.is_empty() => Some(s::RS_LOCKS_NONE.into()),
                Some(Ok(_)) => None,
            };
            col = col.child(row(
                Item::Lfs,
                s::RS_LOCKS.get(),
                summary,
                pointer(
                    small("set-locks", s::RS_LOCKS_LOAD.get(), true)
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
                        crate::msg!("lfs-locked-by-owner", owner = lk.owner)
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
                                s::RS_LFS_PRUNE_TITLE.get(),
                                s::RS_LFS_PRUNE_BODY.into(),
                                s::RS_LFS_PRUNE.get(),
                                |this, w, cx| {
                                    this.doing(s::CLEANING_LFS, "");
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
            s::SET_DETAILS.get(),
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
                s::SET_FOLDER.get(),
                state.repo.root.display().to_string(),
            ));
            col = col.child(line(
                "set-d-format",
                s::RS_OBJECT_FORMAT.get(),
                crate::ui::strings::object_format(&state.repo.format),
            ));
            if state.repo.bare {
                col = col.child(line(
                    "set-d-bare",
                    s::RS_BARE.get(),
                    s::BARE_NO_WORK_TREE.into(),
                ));
            }
            if let Some(p) = &state.josh.program {
                let v = match &rp.josh_version {
                    Some(v) => format!("{} ({v})", p.display()),
                    None => p.display().to_string(),
                };
                col = col.child(line("set-d-josh", s::JOSH_PROGRAM.get(), v));
            }
            if l.used {
                col = col.child(line(
                    "set-d-lfs",
                    s::RS_LFS_VERSION.get(),
                    l.version.clone().unwrap_or_default(),
                ));
            }
        }
        col.into_any_element()
    }
}
