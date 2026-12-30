//! The commit box's words outlive the tab: kept per repository folder as they are typed
//! (`app::drafts`), and back in the box when that folder is opened again.

use super::*;
use crate::app::drafts::{Draft, Drafts};

impl gpui_kit::Global for Shared {}

/// Every tab's drafts, apart from `AppState` so that a keystroke wakes no other tab.
#[derive(Default)]
struct Shared(Drafts);

/// How long typing rests before the file is written.
const REST: Duration = Duration::from_millis(500);

fn shared(cx: &mut App) -> &mut Drafts {
    if !cx.has_global::<Shared>() {
        // A test starts with none, whatever an earlier one left in the shared test folder.
        let drafts = match Drafts::file() {
            Some(f) if !cfg!(test) => Drafts::load_from(&f),
            _ => Drafts::default(),
        };
        cx.set_global(Shared(drafts));
    }
    &mut cx.global_mut::<Shared>().0
}

/// Writes what was typed since the last write.
pub(crate) fn save(cx: &mut App) {
    if let Some(f) = Drafts::file()
        && let Err(e) = shared(cx).save_to(&f)
    {
        tracing::warn!("could not save commit message drafts: {e}");
    }
}

impl Tab {
    /// The commit box changed (or only blinked): its words are kept for the folder they were
    /// typed in. While amending, the box holds an old commit's message, which is no draft.
    pub(super) fn keep_draft(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.draft_root.clone() else {
            return;
        };
        if self.commit_box.amend {
            return;
        }
        let draft = Draft {
            summary: self.commit_box.summary.read(cx).value().to_string(),
            description: self.commit_box.description.read(cx).value().to_string(),
        };
        if shared(cx).set(&root, draft) {
            self._draft_task = Some(cx.spawn(async move |_, cx| {
                cx.background_executor().timer(REST).await;
                cx.update(save);
            }));
        }
    }

    /// Puts the open folder's words in the box, once per folder. Those of the folder shown
    /// before are kept already.
    pub(super) fn bring_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.opening.is_some() {
            return;
        }
        let Some(root) = self.root().filter(|r| self.draft_root.as_ref() != Some(r)) else {
            return;
        };
        self.draft_root = Some(root.clone());
        self.commit_box.amend = false;
        let draft = shared(cx).get(&root);
        self.commit_box
            .summary
            .update(cx, |i, cx| i.set_value(draft.summary, window, cx));
        self.commit_box
            .description
            .update(cx, |i, cx| i.set_value(draft.description, window, cx));
    }
}
