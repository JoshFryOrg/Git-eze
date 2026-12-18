//! Loading more history, file lists and pictures; marking rows; middle-click autoscroll.

use super::*;

impl Tab {
    pub(in crate::ui::tab) fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_mut() else {
            return;
        };
        if state.loading_page || !state.more || state.refreshing {
            return;
        }
        state.loading_page = true;
        let repo = state.repo.clone();
        let skip = state.listed;
        let stashes = state.stashes.clone();
        let mut walk = state.walk.clone();
        walk.private_refs = self.settings.show_private_refs;
        cx.spawn(async move |this, cx| {
            let result = async move { repo.graph_page(&walk, skip, PAGE, &stashes).await }.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.repo.as_mut() {
                    state.loading_page = false;
                    // A refresh in between reset the graph: this page no longer lines up.
                    if state.listed != skip {
                        return;
                    }
                    match result {
                        Ok((commits, listed)) => state.append_page(commits, listed),
                        Err(e) => state.error = Some(e.to_string()),
                    }
                }
                this.read_signatures(cx);
                this.continue_jump(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui::tab) fn on_open(
        &mut self,
        _: &OpenRepo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(s::OPEN_PROMPT.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| this.open(path, cx));
            }
        })
        .detach();
    }

    pub(in crate::ui::tab) fn start_autoscroll(
        &mut self,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.autoscroll = Some(AutoScroll::new(at));
        let handle = self.graph_scroll.clone();
        self._autoscroll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let alive = this.update(cx, |this, cx| {
                    let Some(auto) = this.autoscroll else {
                        return false;
                    };
                    let step = auto.step();
                    if step != 0. {
                        let base = handle.0.borrow().base_handle.clone();
                        let offset = base.offset();
                        let y = autoscroll::apply(offset.y, step, base.max_offset().y);
                        base.set_offset(point(offset.x, y));
                        cx.notify();
                    }
                    true
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        }));
        cx.notify();
    }

    /// Marks graph rows for actions on several commits: Ctrl (Cmd) toggles one, Shift marks the
    /// run from the selected row; a plain click clears the marks.
    pub(in crate::ui::tab) fn mark(&mut self, ix: usize, toggle: bool, range: bool) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if ix == 0 {
            self.marked.clear();
            return;
        }
        let id = state.commits[ix - 1].id.clone();
        let current = match state.selection {
            Selection::Commit(i) => state.commits.get(i).map(|c| (i, c.id.clone())),
            Selection::WorkingTree => None,
        };
        if range && let Some((i, _)) = current {
            let (a, b) = if i < ix - 1 { (i, ix - 1) } else { (ix - 1, i) };
            self.marked = state.commits[a..=b].iter().map(|c| c.id.clone()).collect();
        } else if toggle {
            if self.marked.is_empty()
                && let Some((_, cur)) = current
            {
                self.marked.push(cur);
            }
            if let Some(p) = self.marked.iter().position(|m| *m == id) {
                self.marked.remove(p);
            } else {
                self.marked.push(id);
            }
        } else {
            self.marked = vec![id];
        }
    }

    /// Reads every file at commit `id` for the "All files" view of its file panel.
    pub(in crate::ui::tab) fn load_all_files(&mut self, id: String, cx: &mut Context<Self>) {
        if self.all_files_list.as_ref().is_some_and(|(c, _)| *c == id) {
            return;
        }
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        self.all_files_list = None;
        cx.spawn(async move |this, cx| {
            let list = {
                let id = id.clone();
                async move { repo.tree_files(&id).await }
                    .await
                    .map_err(|e| e.to_string())
            };
            let _ = this.update(cx, |this, cx| {
                let current = this
                    .repo
                    .as_ref()
                    .and_then(|s| s.selected_commit())
                    .is_some_and(|c| c.id == id);
                if current {
                    this.all_files_list = Some((id, list));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Opens or closes every folder of the file trees on screen (keys Right / Left in the file
    /// list). Closing forgets the user's choices, so every folder starts closed again.
    pub(in crate::ui::tab) fn set_all_folders(&mut self, open: bool, cx: &mut Context<Self>) {
        if !open {
            self.open_folders.clear();
            cx.notify();
            return;
        }
        let mut paths: Vec<String> = Vec::new();
        if let Some(state) = self.repo.as_ref() {
            if let Some((_, files)) = &state.commit_files {
                paths.extend(files.iter().map(|f| f.path.clone()));
            }
            if let Some(st) = &state.status {
                paths.extend(st.files.iter().map(|f| f.path.clone()));
            }
        }
        if let Some((_, Ok(list))) = &self.all_files_list {
            paths.extend(list.iter().cloned());
        }
        for p in paths {
            let mut dir = p.as_str();
            while let Some((parent, _)) = dir.rsplit_once('/') {
                for list in ["cfile", "afile", "unstaged", "staged", "conflicted"] {
                    self.open_folders.insert((list, parent.to_string()), true);
                }
                dir = parent;
            }
        }
        cx.notify();
    }

    /// Starts fetching pictures for authors not seen yet (visible rows only).
    pub(in crate::ui::tab) fn request_avatars(
        &mut self,
        wanted: Vec<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        if self.settings.no_avatars {
            return;
        }
        let Some(dir) = avatar::cache_dir() else {
            return;
        };
        let github_repo = self.repo.as_ref().and_then(|s| s.github_repo.clone());
        let gh = self.repo.as_ref().map(|s| {
            // As the repository's own GitHub account (D15), like every other gh call for it.
            crate::forge::github::accounts::runner_in(
                self.settings.gh(),
                &s.repo.root,
                self.log.clone(),
                self.gh_config_dir(cx).as_deref(),
            )
        });
        for (email, commit) in wanted {
            if !self.avatars.begin(&email) {
                continue;
            }
            let lookup = Lookup {
                email,
                commit,
                github_repo: github_repo.clone(),
            };
            let (avatars, gh, dir) = (self.avatars.clone(), gh.clone(), dir.clone());
            cx.spawn(async move |this, cx| {
                let result = {
                    let lookup = lookup.clone();
                    async move { avatar::resolve(&lookup, gh.as_ref(), &dir).await }.await
                };
                avatars.finish(&lookup.email, result);
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
    }

    /// Starts fetching one GitHub owner's (or account's) picture once (off with `no_avatars`).
    pub(in crate::ui::tab) fn request_owner_picture(
        &mut self,
        owner: String,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = avatar::cache_dir() else {
            return;
        };
        if self.settings.no_avatars {
            return;
        }
        let key = avatar::owner_key(&owner);
        if !self.avatars.begin(&key) {
            return;
        }
        let avatars = self.avatars.clone();
        cx.spawn(async move |this, cx| {
            let result = async move { avatar::resolve_owner(&owner, &dir).await }.await;
            avatars.finish(&key, result);
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
}
