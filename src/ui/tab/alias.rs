//! A repository's alias: the name the app shows for it instead of its folder's.

use super::*;

impl Tab {
    /// Asks for the open repository's alias.
    pub fn ask_alias(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(root) = self.root() {
            self.ask_alias_of(root, window, cx);
        }
    }

    /// Asks for `repo`'s alias, starting from the name shown now. An empty one takes it off.
    pub(in crate::ui::tab) fn ask_alias_of(
        &mut self,
        repo: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = app_state::settings(cx).repo_name(&repo);
        self.prompt_checked(
            window,
            cx,
            (s::ALIAS_TITLE.get(), s::ALIAS_SAVE.get()),
            vec![(s::ALIAS_FIELD.get(), now)],
            |_| None,
            move |_, v, _, cx| {
                app_state::update_settings(cx, |s| {
                    s.set_alias(&repo, &v[0]);
                });
            },
        );
    }
}
