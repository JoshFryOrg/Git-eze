//! Editing a working-tree file in place (N2l): gpui-kit's code editor (line numbers, syntax
//! colours from the file's extension) shown in place of the diff, with Back to the diff. Reads
//! and writes go through `app::file_edit` (atomic save, line endings, BOM and encoding kept,
//! refusals as one plain line); word completion is `app::autocomplete`, fed by this file and
//! every other open editor. Unsaved changes ask before the editor closes, another file opens,
//! the tab changes or the window closes (Save, Discard, Cancel). A save over a file that
//! changed on disk since it was read asks first (Overwrite, Reload, Cancel); a clean editor
//! reloads by itself when the file changes.

use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{
    CompletionProvider, Editor, EditorState, Enter, Escape, IndentInline, InputEvent,
    RangeDecoration, RangeDecorationCollection, RangeDecorationStyle, Redo, Rope, RopeExt as _,
    Search, Undo,
};

use super::*;
use crate::app::file_edit::{self, Disk, Format, SaveError, Stamp};
use crate::app::{autocomplete, unusual};
use crate::git::ops;
use crate::ui::button::{self as button, Size};
use crate::ui::zoom::px;

/// What runs once the user has answered the leave prompt (or at once with nothing unsaved).
pub(crate) type Leave = Box<dyn FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// The open editor: one file of this tab's repository.
pub(super) struct FileEditor {
    /// The repository path, `/`-separated.
    pub path: String,
    abs: PathBuf,
    format: Format,
    /// What the file on disk held when it was last read or saved.
    stamp: Stamp,
    /// What runs after a save that stopped at the changed-on-disk prompt.
    after_conflict: Option<Leave>,
    /// The text as last read or saved, to tell whether there are unsaved changes.
    saved: String,
    state: Entity<EditorState>,
    dirty: bool,
    saving: bool,
    error: Option<String>,
    unusual: Option<RangeDecorationCollection>,
    _sub: Subscription,
}

/// Every editor open in the app, for word completion across them.
#[derive(Default)]
struct OpenEditors(Vec<WeakEntity<EditorState>>);

impl Global for OpenEditors {}

/// Completion from the words in the open files (`app::autocomplete`), no language server.
struct Words {
    /// This editor: its text arrives as the rope (it is being updated, so it is not read).
    own: EntityId,
}

impl CompletionProvider for Words {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _: lsp_types::CompletionContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<lsp_types::CompletionResponse>> {
        let full = text.to_string();
        let (start, prefix) = autocomplete::prefix_at(&full, offset);
        let others: Vec<String> = cx
            .try_global::<OpenEditors>()
            .map(|o| o.0.clone())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|w| w.upgrade())
            .filter(|e| e.entity_id() != self.own)
            .map(|e| e.read(cx).value().to_string())
            .collect();
        let mut sources: Vec<&str> = vec![&full];
        sources.extend(others.iter().map(String::as_str));
        let range = lsp_types::Range {
            start: text.offset_to_position(start),
            end: text.offset_to_position(start + prefix.len()),
        };
        let items = autocomplete::suggest(prefix, &sources, autocomplete::LIMIT)
            .into_iter()
            .map(|w| lsp_types::CompletionItem {
                label: w.clone(),
                text_edit: Some(lsp_types::CompletionTextEdit::Edit(lsp_types::TextEdit {
                    range,
                    new_text: w,
                })),
                ..Default::default()
            })
            .collect();
        Task::ready(Ok(lsp_types::CompletionResponse::Array(items)))
    }

    fn is_completion_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        !new_text.is_empty() && new_text.chars().all(autocomplete::is_word)
    }
}

/// The keys the window binds everywhere but the editor needs for itself: undo, redo and find
/// in the text, not in the repository (a binding with no context outranks the editor's own).
pub fn bind_editor_keys(cx: &mut App) {
    #[cfg(target_os = "macos")]
    let (undo, redo, redo2, find) = ("cmd-z", "cmd-shift-z", "cmd-y", "cmd-f");
    #[cfg(not(target_os = "macos"))]
    let (undo, redo, redo2, find) = ("ctrl-z", "ctrl-shift-z", "ctrl-y", "ctrl-f");
    let ctx = Some("FileEditor > Input");
    cx.bind_keys([
        KeyBinding::new(undo, Undo, ctx),
        KeyBinding::new(redo, Redo, ctx),
        KeyBinding::new(redo2, Redo, ctx),
        KeyBinding::new(find, Search, ctx),
    ]);
}

impl Workspace {
    /// The open editor has changes not saved.
    pub(crate) fn editor_dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.dirty)
    }

    /// The file the open diff (or the blame) shows, for Edit with no row chosen.
    fn shown_path(&self) -> Option<String> {
        self.diff_open
            .as_ref()
            .map(|s| s.path().to_string())
            .or_else(|| self.explore_path())
    }

    /// Opens `path` (a repository path) in the editor, in place of the diff. A file that cannot
    /// be edited is refused with one line in the error banner.
    pub(super) fn edit_file(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ed) = self.editor.as_ref() {
            if ed.path == path {
                let state = ed.state.clone();
                state.update(cx, |s, cx| s.focus(window, cx));
                return;
            }
            let p = path.clone();
            self.ask_leave(
                true,
                Box::new(move |this, w, cx| this.edit_file(p, w, cx)),
                window,
                cx,
            );
            return;
        }
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if state.repo.bare {
            self.op_error = Some(s::EDIT_OUTSIDE.into());
            cx.notify();
            return;
        }
        let root = state.repo.root.clone();
        let rel = path.clone();
        cx.spawn_in(window, async move |this, cx| {
            let loaded = cx
                .background_spawn(async move { file_edit::load(&root, &rel) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match loaded {
                Ok((abs, loaded)) => this.show_editor(path, abs, loaded, window, cx),
                Err(r) => {
                    this.op_error = Some(s::edit_refusal(&r));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn show_editor(
        &mut self,
        path: String,
        abs: PathBuf,
        loaded: file_edit::Loaded,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ext = std::path::Path::new(&path)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let text = loaded.text.clone();
        let state = cx.new(|cx| {
            let mut st = EditorState::new(window, cx).soft_wrap(false);
            if !ext.is_empty() {
                st = st.language(ext);
            }
            st.set_value(text.clone(), window, cx);
            st
        });
        let own = state.entity_id();
        state.update(cx, |s, _| {
            s.lsp_mut().completion_provider = Some(Rc::new(Words { own }));
        });
        cx.default_global::<OpenEditors>()
            .0
            .retain(|w| w.upgrade().is_some());
        cx.default_global::<OpenEditors>().0.push(state.downgrade());
        let sub = cx.subscribe_in(&state, window, |this, _, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                this.editor_changed(cx);
            }
        });
        self.op_error = None;
        self.editor = Some(FileEditor {
            path,
            abs,
            format: loaded.format,
            stamp: loaded.stamp,
            after_conflict: None,
            saved: loaded.text,
            state: state.clone(),
            dirty: false,
            saving: false,
            error: None,
            unusual: None,
            _sub: sub,
        });
        self.mark_unusual(cx);
        state.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    fn editor_changed(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        let dirty = ed.state.read(cx).value().as_ref() != ed.saved;
        if dirty != ed.dirty {
            ed.dirty = dirty;
            cx.notify();
        }
        self.mark_unusual(cx);
    }

    /// Boxes around invisible and unusual characters (N2k), redrawn as the text changes.
    fn mark_unusual(&mut self, cx: &mut Context<Self>) {
        let on = self.settings.show_unusual_chars;
        let warning = cx.theme().warning;
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        let ranges: Vec<Range<usize>> = if on {
            unusual::find_all(&ed.state.read(cx).value())
        } else {
            Vec::new()
        };
        let marks: Vec<RangeDecoration> = ranges
            .into_iter()
            .map(|r| {
                RangeDecoration::new(r)
                    .with_style(RangeDecorationStyle::Frame)
                    .with_color(warning)
            })
            .collect();
        match ed.unusual.as_ref() {
            Some(c) => c.set(marks, cx),
            None if !marks.is_empty() => {
                let c = ed
                    .state
                    .update(cx, |s, cx| s.create_range_decorations_collection(marks, cx));
                ed.unusual = Some(c);
            }
            None => {}
        }
    }

    /// Writes the editor's text (`app::file_edit::save`), then runs `then`. The watcher sees the
    /// file change; a refresh is asked for too so staging and the diff follow at once.
    fn save_editor(&mut self, then: Option<Leave>, window: &mut Window, cx: &mut Context<Self>) {
        self.save_editor_as(then, true, window, cx);
    }

    /// As `save_editor`; with `check`, a file changed on disk since it was read stops the save
    /// and asks (Overwrite, Reload, Cancel); without, it is overwritten (the user chose so).
    fn save_editor_as(
        &mut self,
        then: Option<Leave>,
        check: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        if ed.saving {
            return;
        }
        let text = ed.state.read(cx).value().to_string();
        let (abs, format) = (ed.abs.clone(), ed.format);
        let expected = check.then_some(ed.stamp);
        ed.saving = true;
        ed.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let written = text.clone();
            let result = cx
                .background_spawn(async move {
                    file_edit::save_checked(&abs, &written, format, expected)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let mut changed = false;
                if let Some(ed) = this.editor.as_mut() {
                    ed.saving = false;
                    match &result {
                        Ok(stamp) => {
                            ed.dirty = ed.state.read(cx).value().as_ref() != text;
                            ed.saved = text;
                            ed.stamp = *stamp;
                        }
                        Err(SaveError::Changed) => changed = true,
                        Err(e) => ed.error = Some(format!("{}: {e}", s::EDIT_SAVE_FAILED)),
                    }
                }
                cx.notify();
                if changed {
                    this.ask_changed_on_disk(then, window, cx);
                    return;
                }
                if result.is_ok() {
                    this.refresh_soon(cx);
                    if let Some(then) = then {
                        then(this, window, cx);
                    }
                }
            });
        })
        .detach();
    }

    /// The file changed on disk under unsaved edits: Overwrite it, Reload it (dropping the
    /// edits, after a second confirmation) or Cancel (keep editing; nothing is written).
    fn ask_changed_on_disk(
        &mut self,
        then: Option<Leave>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        ed.after_conflict = then;
        let path = ed.path.clone();
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let (wo, wr, wc) = (weak.clone(), weak.clone(), weak.clone());
            let footer = crate::ui::pattern::dialog_footer()
                .child(
                    button::secondary("edit-changed-cancel", Size::Regular)
                        .label(s::CANCEL)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = wc.update(cx, |this, cx| {
                                if let Some(ed) = this.editor.as_mut() {
                                    ed.after_conflict = None;
                                }
                                cx.notify();
                            });
                        }),
                )
                .child(
                    button::danger("edit-changed-reload", Size::Regular)
                        .label(s::EDIT_RELOAD)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = wr.update(cx, |this, cx| {
                                if let Some(ed) = this.editor.as_mut() {
                                    ed.after_conflict = None;
                                }
                                let path = this
                                    .editor
                                    .as_ref()
                                    .map(|e| e.path.clone())
                                    .unwrap_or_default();
                                this.confirm(
                                    w,
                                    cx,
                                    s::EDIT_RELOAD_TITLE,
                                    s::edit_reload_body(&path),
                                    s::EDIT_RELOAD,
                                    |this, _, cx| this.reload_editor(true, cx),
                                );
                            });
                        }),
                )
                .child(
                    button::primary("edit-changed-overwrite", Size::Regular)
                        .label(s::EDIT_OVERWRITE)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = wo.update(cx, |this, cx| {
                                let then =
                                    this.editor.as_mut().and_then(|e| e.after_conflict.take());
                                this.save_editor_as(then, false, w, cx);
                            });
                        }),
                );
            dialog
                .title(s::EDIT_CHANGED_TITLE)
                .child(div().text_sm().child(s::edit_changed_body(&path)))
                .footer(footer)
        });
    }

    /// Reads the open file again when it changed on disk. Only a clean editor reloads, unless
    /// `discard` (the user confirmed dropping their edits). A deleted or unreadable file is
    /// left as it is in the editor (a save writes it back).
    pub(super) fn reload_editor(&mut self, discard: bool, cx: &mut Context<Self>) {
        let Some(ed) = self.editor.as_ref() else {
            return;
        };
        if ed.saving || (ed.dirty && !discard) {
            return;
        }
        let (abs, stamp, path) = (ed.abs.clone(), ed.stamp, ed.path.clone());
        let Some(handle) = self.window_handle else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let read = cx
                .background_spawn(async move {
                    if !discard && file_edit::disk_state(&abs, stamp) != Disk::Changed {
                        return None;
                    }
                    let bytes = std::fs::read(&abs).ok()?;
                    file_edit::decode(&bytes).ok()
                })
                .await;
            let Some(loaded) = read else {
                return;
            };
            let _ = handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    let Some(ed) = this.editor.as_mut() else {
                        return;
                    };
                    // Another file opened meanwhile, or edits began: leave it alone.
                    if ed.path != path || ed.saving || (ed.dirty && !discard) {
                        return;
                    }
                    ed.format = loaded.format;
                    ed.stamp = loaded.stamp;
                    ed.saved = loaded.text.clone();
                    ed.dirty = false;
                    ed.error = None;
                    ed.state
                        .update(cx, |s, cx| s.set_value(loaded.text, window, cx));
                    this.mark_unusual(cx);
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// Closes the editor (after asking, with unsaved changes) and shows what it covered: the
    /// diff or the blame it was opened from, else the file's working-tree diff.
    pub(super) fn back_to_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_leave(
            true,
            Box::new(|this, w, cx| {
                if this.diff_open.is_none() && this.explore.is_none() {
                    // `ask_leave` already closed the editor; its path is in `last_edited`.
                    if let Some(path) = this.last_edited.take() {
                        let untracked = this.repo.as_ref().is_some_and(|s| {
                            s.status.as_ref().is_some_and(|st| {
                                st.files.iter().any(|f| {
                                    f.path == path && matches!(f.state, FileState::Untracked)
                                })
                            })
                        });
                        this.open_diff(
                            if untracked {
                                PatchSource::Untracked { path }
                            } else {
                                PatchSource::Unstaged { path }
                            },
                            cx,
                        );
                    }
                }
                window_focus(w, &this.diff_focus, cx);
            }),
            window,
            cx,
        );
    }

    /// Runs `then` once nothing unsaved stands in the way: at once when the editor is clean (or
    /// closed), else after the Save / Discard / Cancel prompt. `close` also closes the editor (a
    /// tab switch keeps it open; Discard then puts the saved text back).
    pub(crate) fn ask_leave(
        &mut self,
        close: bool,
        then: Leave,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editor_dirty() {
            if close {
                self.close_editor(cx);
            }
            then(self, window, cx);
            return;
        }
        let path = self
            .editor
            .as_ref()
            .map(|e| e.path.clone())
            .unwrap_or_default();
        self.editor_leave = Some((close, then));
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let (ws, wd, wc) = (weak.clone(), weak.clone(), weak.clone());
            let footer = crate::ui::pattern::dialog_footer()
                .child(
                    button::secondary("edit-leave-cancel", Size::Regular)
                        .label(s::CANCEL)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = wc.update(cx, |this, cx| {
                                this.editor_leave = None;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    button::danger("edit-leave-discard", Size::Regular)
                        .label(s::EDIT_DISCARD)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = wd.update(cx, |this, cx| this.leave_answered(false, w, cx));
                        }),
                )
                .child(
                    button::primary("edit-leave-save", Size::Regular)
                        .label(s::SAVE)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = ws.update(cx, |this, cx| this.leave_answered(true, w, cx));
                        }),
                );
            dialog
                .title(s::EDIT_LEAVE_TITLE)
                .child(div().text_sm().child(s::edit_leave_body(&path)))
                .footer(footer)
        });
    }

    fn leave_answered(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((close, then)) = self.editor_leave.take() else {
            return;
        };
        let finish: Leave = Box::new(move |this, w, cx| {
            if close {
                this.close_editor(cx);
            }
            then(this, w, cx);
        });
        if save {
            self.save_editor(Some(finish), window, cx);
        } else {
            if let Some(ed) = self.editor.as_mut() {
                let saved = ed.saved.clone();
                ed.state.update(cx, |s, cx| s.set_value(saved, window, cx));
                ed.dirty = false;
            }
            finish(self, window, cx);
        }
    }

    fn close_editor(&mut self, cx: &mut Context<Self>) {
        if let Some(ed) = self.editor.take() {
            self.last_edited = Some(ed.path);
            cx.notify();
        }
    }

    /// From a place with no window at hand (opening another file's diff): asks on the next
    /// frame, in the window this tab last drew in.
    pub(super) fn ask_leave_later(&mut self, then: Leave, cx: &mut Context<Self>) {
        let Some(handle) = self.window_handle else {
            return;
        };
        let weak = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                let _ = weak.update(cx, |this, cx| this.ask_leave(true, then, window, cx));
            });
        });
    }

    /// Opens `path` in the user's editor (`core.editor`) or the OS default program.
    pub(super) fn open_in_editor(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        let repo = state.repo.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let file =
                        file_edit::resolve(&repo.root, &path).map_err(|r| s::edit_refusal(&r))?;
                    let editor = repo.core_editor().ok().flatten();
                    ops::open_in_editor(editor.as_deref(), &file)
                        .map_err(|e| format!("{}: {e}", s::EDIT_OPEN_FAILED))
                })
                .await;
            if let Err(e) = result {
                let _ = this.update(cx, |this, cx| {
                    this.op_error = Some(e);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn on_edit_file(
        &mut self,
        _: &EditFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = self.shown_path() {
            self.edit_file(path, window, cx);
        }
    }

    pub(super) fn on_open_in_editor(
        &mut self,
        _: &OpenInEditor,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = self
            .editor
            .as_ref()
            .map(|e| e.path.clone())
            .or_else(|| self.shown_path());
        if let Some(path) = path {
            self.open_in_editor(path, cx);
        }
    }

    /// The editor pane: the file's path with an Unsaved mark, Save, Open in external editor and
    /// Back; then the text.
    pub(super) fn render_editor(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(ed) = self.editor.as_ref() else {
            return div().into_any_element();
        };
        let (path, dirty, saving, error) = (ed.path.clone(), ed.dirty, ed.saving, ed.error.clone());
        let state = ed.state.clone();
        let menu_open = {
            let st = state.clone();
            move |cx: &App| st.read(cx).completion_menu_state().open
        };
        div()
            .id("editor-pane")
            .key_context("FileEditor")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .on_action(cx.listener(|this, _: &SaveFile, w, cx| this.save_editor(None, w, cx)))
            .on_action(cx.listener(|this, _: &BackToDiff, w, cx| this.back_to_diff(w, cx)))
            // Escape the editor itself had no use for (no menu, no extra cursors) goes back.
            .on_action(cx.listener(|this, _: &Escape, w, cx| this.back_to_diff(w, cx)))
            // Tab accepts the open completion, as Enter does; otherwise it indents.
            .capture_action(move |_: &IndentInline, window, cx| {
                if menu_open(cx) {
                    window.dispatch_action(
                        Box::new(Enter {
                            secondary: false,
                            shift: false,
                        }),
                        cx,
                    );
                    cx.stop_propagation();
                }
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .map(crate::ui::size::pane_header)
                    .overflow_hidden()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(clip("editor-path", path.clone()).flex_1().min_w(px(48.)))
                    .when(dirty || saving, |d| {
                        d.child(
                            crate::ui::pattern::badge("editor-dirty", cx)
                                .text_color(theme.warning)
                                .child(if saving {
                                    s::EDIT_SAVING
                                } else {
                                    s::EDIT_UNSAVED
                                }),
                        )
                    })
                    .child(crate::ui::toolbar::pointer(
                        button::icon("editor-save", icons::SAVE, s::EDIT_SAVE_TIP, false)
                            .on_click(cx.listener(|this, _, w, cx| this.save_editor(None, w, cx))),
                        true,
                    ))
                    .child(crate::ui::toolbar::pointer(
                        button::icon(
                            "editor-external",
                            icons::OPEN_EXTERNAL,
                            s::OPEN_IN_EDITOR,
                            false,
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.open_in_editor(path.clone(), cx)
                            }),
                        ),
                        true,
                    ))
                    .child(crate::ui::toolbar::pointer(
                        button::icon("editor-back", icons::BACK, s::EDIT_BACK_TIP, false)
                            .on_click(cx.listener(|this, _, w, cx| this.back_to_diff(w, cx))),
                        true,
                    )),
            )
            .children(error.map(|e| crate::ui::pattern::error(e, cx)))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(Editor::new(&state).h_full().bordered(false)),
            )
            .into_any_element()
    }
}
