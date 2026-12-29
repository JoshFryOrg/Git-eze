//! What the menus do to things that are not checked out: another branch caught up or pushed, a
//! tag taken off the server, one remote fetched, changed or opened.

use super::*;
use crate::app::drop::DropAction;
use crate::app::repo_view::full_branch_ref;

/// One thing a branch's menu can do to it while another branch is checked out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::ui::tab) enum Other {
    /// Move it straight ahead to `name` (`full` is its ref).
    CatchUp {
        name: String,
        full: String,
    },
    /// Switch to it and merge `current`, the branch checked out now.
    MergeCurrent {
        current: String,
    },
    Push,
}

impl Tab {
    /// What can be done now to local branch `r` without it being checked out. One that is open in
    /// another worktree can only be pushed: git refuses to move or open it here.
    pub(in crate::ui::tab) fn other_branch_actions(&self, r: &Ref) -> Vec<Other> {
        let Some(st) = self.repo.as_ref() else {
            return Vec::new();
        };
        if r.kind != RefKind::Branch || r.is_head {
            return Vec::new();
        }
        let mut out = Vec::new();
        if st.held_elsewhere(&r.name).is_none() {
            let ahead = st.ahead_of_other(r);
            let current = st.refs.iter().find(|x| x.is_head);
            let reached = |x: &Ref| ahead.iter().any(|a| a.name == x.name && a.kind == x.kind);
            for to in &ahead {
                if let Some(full) = full_branch_ref(to) {
                    out.push(Other::CatchUp {
                        name: to.name.clone(),
                        full,
                    });
                }
            }
            // Not when it can simply catch up, nor when it has everything already.
            if let Some(c) = current
                && !reached(c)
                && c.target != r.target
                && st.catch_up_target(r).is_none()
            {
                out.push(Other::MergeCurrent {
                    current: c.name.clone(),
                });
            }
        }
        let in_step = r.upstream.is_some() && !r.gone && r.ahead == 0;
        if !st.remotes.is_empty() && !in_step {
            out.push(Other::Push);
        }
        out
    }

    pub(in crate::ui::tab) fn run_other(
        &mut self,
        branch: String,
        act: Other,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_act() {
            return;
        }
        match act {
            Other::CatchUp { full, .. } => self.catch_up_other(branch, full, window, cx),
            Other::MergeCurrent { current } => self.run_drop(
                DropAction::CheckoutMerge {
                    branch,
                    from: current,
                },
                window,
                cx,
            ),
            Other::Push => self.push_other(branch, window, cx),
        }
    }

    /// Moves `branch`, not checked out, straight ahead to `full_ref`. Nothing is lost and no file
    /// changes, so it does not ask first.
    fn catch_up_other(
        &mut self,
        branch: String,
        full_ref: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_long(s::CATCHING_UP, window, cx, move |r, _| async move {
            r.catch_up_branch(&branch, &full_ref).await
        });
    }

    fn push_other(&mut self, branch: String, window: &mut Window, cx: &mut Context<Self>) {
        self.run_long(s::PUSHING, window, cx, move |r, p| async move {
            r.push_other_branch(&branch, &p).await
        });
    }

    pub(in crate::ui::tab) fn delete_remote_tag(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(remote) = self.repo.as_ref().and_then(|st| st.default_remote()) else {
            return;
        };
        self.confirm(
            window,
            cx,
            s::DELETE_TAG_TITLE.get(),
            crate::msg!("delete-remote-tag-desc", name, remote),
            s::DELETE.get(),
            move |this, window, cx| {
                let (remote, name) = (remote.clone(), name.clone());
                this.run_long_then(
                    s::PUSHING,
                    window,
                    cx,
                    move |r, p| async move { r.delete_remote_tag(&remote, &name, &p).await },
                    |this, _, cx| this.refresh_remote_tags(cx),
                );
            },
        );
    }

    pub(super) fn fetch_one(
        &mut self,
        remote: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_long(s::FETCHING, window, cx, move |r, p| async move {
            r.fetch_remote(&remote, &p).await
        });
    }

    /// Asks for remote `name`'s new address, changes it, then fetches from there.
    pub(in crate::ui::tab) fn ask_remote_address(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = self.remote_url(&name).unwrap_or_default();
        self.prompt_checked(
            window,
            cx,
            (s::REMOTE_ADDRESS_TITLE.get(), s::SAVE.get()),
            vec![(s::REMOTE_ADDRESS.get(), now)],
            |v| v[0].is_empty().then_some(s::REMOTE_NEEDS_ADDRESS.get()),
            move |this, v, window, cx| {
                let (name, url) = (name.clone(), v[0].clone());
                let fetched = name.clone();
                this.doing(s::CHANGING_REMOTE, &name);
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let changed = r.set_remote_url(&name, &url).await;
                        changed.map_err(|e| error_text(&e))
                    },
                    |this, window, cx| {
                        this.forget_provider();
                        this.fetch_one(fetched, window, cx);
                    },
                );
            },
        );
    }

    /// Remote `name`'s address as git's config has it.
    pub(super) fn remote_url(&self, name: &str) -> Option<String> {
        let urls = &self.repo.as_ref()?.remote_urls;
        urls.iter().find(|(n, _)| n == name).map(|(_, u)| u.clone())
    }

    /// Remote `name`'s page on its provider's website, where its address says what that is.
    pub(super) fn remote_page(&self, name: &str) -> Option<String> {
        use crate::forge::ForgeKind::*;
        let forges = &self.repo.as_ref()?.remote_forges;
        let (_, forge) = forges.iter().find(|(n, _)| n == name)?;
        // An Azure DevOps ssh address does not hold its page's.
        if !matches!(forge.kind, GitHub | GitLab | Gitea) || forge.repo.is_empty() {
            return None;
        }
        Some(format!("https://{}/{}", forge.host.as_ref()?, forge.repo))
    }
}

/// The menu items for [`Tab::other_branch_actions`].
pub(super) fn other_branch_items(
    mut menu: Menu,
    weak: &WeakEntity<Tab>,
    r: &Ref,
    cx: &App,
) -> Menu {
    let Some(tab) = weak.upgrade() else {
        return menu;
    };
    for act in tab.read(cx).other_branch_actions(r) {
        let label = match &act {
            Other::CatchUp { name, .. } => s::catch_up(&r.name, name),
            Other::MergeCurrent { current } => s::drop_checkout_merge(current, &r.name),
            Other::Push => crate::msg!("push-branch-named", name = r.name),
        };
        let (weak, branch) = (weak.clone(), r.name.clone());
        menu = menu.item(crate::ui::menus::item(label).on_click(move |_, w, cx| {
            let (branch, act) = (branch.clone(), act.clone());
            let _ = weak.update(cx, |t, cx| t.run_other(branch, act, w, cx));
        }));
    }
    menu
}

/// The tag menu's "Delete from remote…", unless there is no remote or it is known not to have the
/// tag (its tags are read only after a fetch, so not knowing hides nothing).
pub(super) fn remote_tag_items(menu: Menu, weak: &WeakEntity<Tab>, name: &str, cx: &App) -> Menu {
    let on_server = weak.upgrade().is_some_and(|t| {
        let st = t.read(cx).repo.as_ref();
        st.is_some_and(|st| {
            let known = st.remote_tags.as_ref();
            !st.remotes.is_empty() && known.is_none_or(|tags| tags.contains(name))
        })
    });
    if !on_server {
        return menu;
    }
    let (weak, name) = (weak.clone(), name.to_string());
    menu.item(
        crate::ui::menus::item(s::DELETE_REMOTE_BRANCH_MENU).on_click(move |_, w, cx| {
            let _ = weak.update(cx, |t, cx| t.delete_remote_tag(name.clone(), w, cx));
        }),
    )
}
