//! Adding and removing remotes: the "+" on the Remote section, a remote's own menu, and the
//! palette's two commands.

use super::*;

/// The name offered for a new remote: git's usual ones while they are free, else none.
fn suggested_name(remotes: &[String]) -> &'static str {
    ["origin", "upstream"]
        .into_iter()
        .find(|n| !remotes.iter().any(|r| r == n))
        .unwrap_or_default()
}

/// Why a remote cannot be added as typed yet.
fn add_problem(address: &str, name: &str, remotes: &[String]) -> Option<&'static str> {
    if address.is_empty() {
        Some(s::REMOTE_NEEDS_ADDRESS.get())
    } else if name.is_empty() {
        Some(s::REMOTE_NEEDS_NAME.get())
    } else if remotes.iter().any(|r| r == name) {
        Some(s::ERR_REMOTE_EXISTS.get())
    } else {
        None
    }
}

impl Tab {
    /// Asks for an address and a name, adds the remote, then fetches so its branches show. A
    /// fetch that fails (a mistyped address, no sign-in) says so and leaves the remote listed.
    pub(in crate::ui::tab) fn ask_add_remote(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let remotes = self.remotes();
        let name = suggested_name(&remotes).to_string();
        self.prompt_checked(
            window,
            cx,
            (s::ADD_REMOTE_TITLE.get(), s::ADD_REMOTE.get()),
            vec![
                (s::REMOTE_ADDRESS.get(), String::new()),
                (s::REMOTE_NAME.get(), name),
            ],
            move |v| add_problem(&v[0], &v[1], &remotes),
            |this, v, window, cx| {
                let (url, name) = (v[0].clone(), v[1].clone());
                this.doing(s::ADDING_REMOTE, &name);
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let added = r.add_remote(&name, &url).await;
                        added.map_err(|e| error_text(&e))
                    },
                    |this, window, cx| {
                        this.forget_provider();
                        this.fetch(window, cx);
                    },
                );
            },
        );
    }

    /// The palette's Remove remote: straight to the question with one remote, else its name is
    /// asked for first.
    pub(in crate::ui::tab) fn ask_remove_remote(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let remotes = self.remotes();
        match remotes.as_slice() {
            [] => {
                self.op_notice = Some(s::NO_REMOTES.into());
                cx.notify();
            }
            [only] => self.remove_remote(only.clone(), window, cx),
            [first, ..] => self.prompt_checked(
                window,
                cx,
                (s::REMOVE_REMOTE_TITLE.get(), s::REMOVE.get()),
                vec![(s::REMOTE_NAME.get(), first.clone())],
                move |v| (!remotes.contains(&v[0])).then_some(s::REMOTE_UNKNOWN.get()),
                |this, v, window, cx| this.remove_remote(v[0].clone(), window, cx),
            ),
        }
    }

    /// Removes remote `name` after a confirmation.
    pub(in crate::ui::tab) fn remove_remote(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm(
            window,
            cx,
            s::REMOVE_REMOTE_TITLE.get(),
            crate::msg!("remove-remote-desc-name", name),
            s::REMOVE.get(),
            move |this, window, cx| {
                let name = name.clone();
                this.doing(s::REMOVING_REMOTE, &name);
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let removed = r.remove_remote(&name).await;
                        removed.map_err(|e| error_text(&e))
                    },
                    |this, _, _| this.forget_provider(),
                );
            },
        );
    }

    /// Forgets what was read from the old remotes' provider (pull requests, issues, which tags
    /// are on the server): the refresh that follows reads it again for the remotes there are now.
    pub(super) fn forget_provider(&mut self) {
        if let Some(state) = self.repo.as_mut() {
            state.github = Default::default();
            state.remote_tags = None;
        }
    }
}

/// A remote's right-click menu.
pub(super) fn remote_menu(
    weak: WeakEntity<Tab>,
    name: String,
) -> impl Fn(Menu, &mut Window, &mut Context<Menu>) -> Menu + 'static {
    move |mut menu, _, cx| {
        let tab = weak.upgrade();
        let url = tab.as_ref().and_then(|t| t.read(cx).remote_url(&name));
        let page = tab.as_ref().and_then(|t| t.read(cx).remote_page(&name));
        let act = |label: String, f: fn(&mut Tab, String, &mut Window, &mut Context<Tab>)| {
            let (weak, name) = (weak.clone(), name.clone());
            crate::ui::menus::item(label).on_click(move |_, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if this.can_act() {
                        f(this, name.clone(), window, cx)
                    }
                });
            })
        };
        menu = menu
            .item(act(crate::msg!("fetch-remote-named", name), Tab::fetch_one))
            .item(act(
                s::REMOTE_ADDRESS_MENU.to_string(),
                Tab::ask_remote_address,
            ))
            .separator();
        if let Some(page) = page {
            menu = menu.item(
                crate::ui::menus::item(s::OPEN_IN_BROWSER)
                    .on_click(move |_, _, cx| cx.open_url(&page)),
            );
        }
        let forks = tab.as_ref().is_some_and(|t| {
            let t = t.read(cx);
            // The provider read is origin's (else the first remote's).
            let main = t.repo.as_ref().and_then(|s| s.default_remote());
            t.can_fork() && main.as_deref() == Some(name.as_str())
        });
        if forks {
            menu = menu.item(act(s::FORK_MENU.to_string(), |t, _, w, cx| {
                t.ask_fork(w, cx)
            }));
        }
        if let Some(url) = url {
            // A password in the address stays out of the clipboard.
            let url = crate::git::runner::hide_passwords(&url);
            menu = menu.item(crate::ui::menus::item(s::COPY_REMOTE_ADDRESS).on_click(
                move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(url.clone())),
            ));
        }
        menu.separator()
            .item(act(s::REMOVE_REMOTE_MENU.to_string(), Tab::remove_remote))
    }
}

#[cfg(test)]
mod tests {
    use super::{add_problem, suggested_name};
    use crate::ui::strings as s;

    #[test]
    fn a_new_remote_is_offered_a_free_name_and_checked() {
        let one = ["origin".to_string()];
        let two = ["upstream".to_string(), "origin".to_string()];
        assert_eq!(suggested_name(&[]), "origin");
        assert_eq!(suggested_name(&one), "upstream");
        assert_eq!(suggested_name(&two), "");
        assert_eq!(
            add_problem("", "x", &one),
            Some(s::REMOTE_NEEDS_ADDRESS.get())
        );
        assert_eq!(add_problem("u", "", &one), Some(s::REMOTE_NEEDS_NAME.get()));
        assert_eq!(
            add_problem("u", "origin", &one),
            Some(s::ERR_REMOTE_EXISTS.get())
        );
        assert_eq!(add_problem("u", "fork", &one), None);
    }
}
