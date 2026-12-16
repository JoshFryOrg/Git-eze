//! Stacked branches in the window (N2a): the branch menu marks a stack ending at a branch, then
//! rebases it in one go, pushes it, and opens one change request per layer. The git and forge
//! halves are `git::stack`, shared with `git-eze-cli stack`.

use super::*;
use crate::git::stack::{self, Stack};

impl Workspace {
    /// The stack holding `branch`, if one is marked here.
    pub(super) fn stack_of(&self, branch: &str) -> Option<Stack> {
        let root = &self.repo.as_ref()?.repo.root;
        self.settings
            .repo(root)
            .stacks
            .into_iter()
            .find(|s| s.holds(branch))
    }

    /// The branch a new stack grows from: the provider's default branch, else `main` or
    /// `master` when one exists.
    fn stack_base(&self) -> Option<String> {
        let state = self.repo.as_ref()?;
        if let Some(d) = state.github.default_branch.clone() {
            return Some(d);
        }
        ["main", "master"]
            .into_iter()
            .find(|b| {
                state
                    .refs
                    .iter()
                    .any(|r| r.kind == RefKind::Branch && r.name == *b)
            })
            .map(str::to_string)
    }

    /// Finds the chain of branches from the base up to `top` and remembers it as a stack.
    pub(super) fn mark_stack(&mut self, top: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(base) = self.stack_base() else {
            self.op_notice = Some(s::STACK_NO_BASE.to_string());
            cx.notify();
            return;
        };
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        let root = repo.root.clone();
        cx.spawn_in(window, async move |this, cx| {
            let found = cx
                .background_spawn(async move { repo.detect_stack(&base, &top) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match found {
                    Ok(Some(st)) => {
                        this.op_notice = Some(s::stack_marked(&st.branches));
                        crate::ui::app_state::update_settings(cx, |set| {
                            set.update_repo(&root, |p| {
                                p.stacks.retain(|o| !st.branches.iter().any(|b| o.holds(b)));
                                p.stacks.push(st);
                            })
                        });
                    }
                    Ok(None) => this.op_notice = Some(s::STACK_NOT_A_CHAIN.to_string()),
                    Err(e) => this.op_error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn forget_stack(&mut self, branch: String, _: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.repo.as_ref().map(|s| s.repo.root.clone()) else {
            return;
        };
        crate::ui::app_state::update_settings(cx, |set| {
            set.update_repo(&root, |p| p.stacks.retain(|o| !o.holds(&branch)))
        });
        cx.notify();
    }

    /// Rebases the whole stack onto its base after a confirmation naming every branch; each is
    /// backed up first (N1c).
    pub(super) fn rebase_stack(
        &mut self,
        branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(st) = self.stack_of(&branch) else {
            return;
        };
        let body = s::stack_rebase_body(&st.base, &st.branches);
        self.confirm(
            window,
            cx,
            s::STACK_REBASE_TITLE,
            body,
            s::STACK_REBASE_OK,
            move |this, w, cx| {
                let st = st.clone();
                this.run_long(s::REBASING, w, cx, move |r, _| {
                    r.rebase_stack(&st)
                        .map_err(|e| GitError::Other(super::history::explain(r, e)))
                });
            },
        );
    }

    /// Pushes every branch of the stack with a lease, after a confirmation.
    pub(super) fn push_stack(
        &mut self,
        branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(st) = self.stack_of(&branch) else {
            return;
        };
        let remote = self
            .repo
            .as_ref()
            .and_then(|s| s.default_remote())
            .unwrap_or_else(|| "origin".into());
        let body = s::stack_push_body(&remote, &st.branches);
        self.confirm(
            window,
            cx,
            s::STACK_PUSH_TITLE,
            body,
            s::STACK_PUSH_OK,
            move |this, w, cx| {
                let (st, remote) = (st.clone(), remote.clone());
                this.run_long(s::PUSHING, w, cx, move |r, _| r.push_stack(&st, &remote));
            },
        );
    }

    /// Opens a change request for every layer that has none, each based on the layer below.
    pub(super) fn stack_change_requests(
        &mut self,
        branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(st) = self.stack_of(&branch) else {
            return;
        };
        let Some(target) = self.forge_target(cx) else {
            return;
        };
        self.run_write_with(
            window,
            cx,
            move |_| {
                let forge = target.open();
                stack::open_change_requests(forge.as_ref(), &st).map_err(|e| e.to_string())
            },
            |this, opened, _, cx| {
                let made = opened
                    .iter()
                    .filter(|o| matches!(o, stack::Opened::Created { .. }))
                    .count();
                this.op_notice = Some(s::stack_opened(made, opened.len()));
                this.refresh_github(true, cx);
                cx.notify();
            },
        );
    }
}

/// The stack items of a local branch's menu: mark it, or act on the stack it is in.
pub(super) fn stack_items(
    menu: PopupMenu,
    weak: &WeakEntity<Workspace>,
    branch: &str,
    in_stack: bool,
    can_cr: bool,
) -> PopupMenu {
    let item =
        |label: &'static str,
         f: fn(&mut Workspace, String, &mut Window, &mut Context<Workspace>)| {
            let (weak, b) = (weak.clone(), branch.to_string());
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                let _ = weak.update(cx, |this, cx| f(this, b.clone(), window, cx));
            })
        };
    if !in_stack {
        return menu.item(item(s::STACK_MARK, Workspace::mark_stack));
    }
    menu.item(item(s::STACK_REBASE, Workspace::rebase_stack))
        .item(item(s::STACK_PUSH, Workspace::push_stack))
        .item(item(s::STACK_CRS, Workspace::stack_change_requests).disabled(!can_cr))
        .item(item(s::STACK_FORGET, Workspace::forget_stack))
}
