//! Stacked branches in the window (N2a): the branch menu marks a stack ending at a branch, then
//! rebases it in one go, pushes it, and opens one change request per layer. The git and forge
//! halves are `git::stack`, shared with `git-eze-cli stack`.

use super::*;
use crate::git::stack::{self, Stack};

impl Tab {
    /// The stack holding `branch`, if one is marked here.
    pub(super) fn stack_of(&self, branch: &str) -> Option<Stack> {
        self.repo
            .as_ref()?
            .stacks
            .iter()
            .find(|s| s.holds(branch))
            .cloned()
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
        self.doing(s::SAVING_STACK, "");
        self.run_write_with(
            window,
            cx,
            move |repo| async move {
                let repo = &repo;
                {
                    let found = repo
                        .detect_stack(&base, &top)
                        .await
                        .map_err(|e| e.to_string())?;
                    if let Some(st) = &found {
                        repo.mark_stack(st).await.map_err(|e| e.to_string())?;
                    }
                    Ok(found)
                }
            },
            |this, found, _, cx| {
                this.op_notice = Some(match found {
                    Some(st) => s::stack_marked(&st.branches),
                    None => s::STACK_NOT_A_CHAIN.to_string(),
                });
                cx.notify();
            },
        );
    }

    pub(super) fn forget_stack(
        &mut self,
        branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.doing(s::SAVING_STACK, "");
        self.run_write(
            window,
            cx,
            move |repo| async move {
                let repo = &repo;
                repo.forget_stack(&branch).await.map_err(|e| e.to_string())
            },
            |_, _, _| {},
        );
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
            s::STACK_REBASE_TITLE.get(),
            body,
            s::STACK_REBASE_OK.get(),
            move |this, w, cx| {
                let st = st.clone();
                this.run_long(s::REBASING, w, cx, move |r, _| async move {
                    let r = &r;
                    {
                        use super::history::Explained;
                        r.rebase_stack(&st)
                            .await
                            .explained(r)
                            .await
                            .map_err(GitError::Other)
                    }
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
            s::STACK_PUSH_TITLE.get(),
            body,
            s::STACK_PUSH_OK.get(),
            move |this, w, cx| {
                let (st, remote) = (st.clone(), remote.clone());
                this.run_long(s::PUSHING, w, cx, move |r, _| async move {
                    let r = &r;
                    r.push_stack(&st, &remote).await
                });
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
        self.doing(s::OPENING_REQUESTS, "");
        self.run_write_with(
            window,
            cx,
            move |_| async move {
                {
                    let forge = target.open();
                    stack::open_change_requests(forge.as_ref(), &st)
                        .await
                        .map_err(|e| e.to_string())
                }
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
    weak: &WeakEntity<Tab>,
    branch: &str,
    in_stack: bool,
    can_cr: bool,
) -> PopupMenu {
    let item = |label: &'static str, f: fn(&mut Tab, String, &mut Window, &mut Context<Tab>)| {
        let (weak, b) = (weak.clone(), branch.to_string());
        crate::ui::menus::item(label).on_click(move |_, window, cx| {
            let _ = weak.update(cx, |this, cx| f(this, b.clone(), window, cx));
        })
    };
    if !in_stack {
        return menu.item(item(s::STACK_MARK.get(), Tab::mark_stack));
    }
    menu.item(item(s::STACK_REBASE.get(), Tab::rebase_stack))
        .item(item(s::STACK_PUSH.get(), Tab::push_stack))
        .item(item(s::STACK_CRS.get(), Tab::stack_change_requests).disabled(!can_cr))
        .item(item(s::STACK_FORGET.get(), Tab::forget_stack))
}
