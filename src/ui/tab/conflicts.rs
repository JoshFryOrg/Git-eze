//! The conflict editor, shown in place of the graph for one file in conflict: one card per
//! conflict with the two versions and "Keep current (main)" / "Take incoming (feature)" / "Keep
//! both", named after the real branches (S4b, audit fix 7); the raw text with git's markers, the
//! two sides and the editable result sit behind Details. Then whole-file choices, the user's merge
//! tool, and a plain-words card for the cases that are not text (deleted on one side, binary,
//! submodule, renames). Every write goes through `run_write`; the file's bytes are kept as read, so line
//! endings and encoding survive (`git::conflict::{Doc, apply_edit}`).

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{
    Editor, EditorState, InputEvent, LineDecoration, LineDecorationCollection,
    LineDecorationProvider, Position,
};

use super::branches::error_text;
use super::*;
use crate::git::GitError;
use crate::git::conflict::{self, Choice, Conflict, ConflictKind, Doc, Region, Side, View};
use crate::git::history::InProgress;
use crate::git::refs::Ref;
use crate::git::repo::Repo;

/// A resolving write for one path, shared by the buttons that offer it.
type ResolveFn =
    Arc<dyn Fn(Repo, String) -> smol::future::Boxed<Result<(), GitError>> + Send + Sync>;

/// The open conflict. Per window, so it lives on the `Tab`.
pub(super) struct ConflictEditor {
    pub(super) path: String,
    /// `None` while loading.
    pub(super) conflict: Option<Conflict>,
    /// The result's bytes: the working file as read, with the user's choices and edits applied.
    pub(super) master: Vec<u8>,
    /// The result is UTF-8 text the user can type in.
    editable: bool,
    ours_name: String,
    theirs_name: String,
    /// The bare branch (or commit) names the choice buttons carry.
    ours_short: Option<String>,
    theirs_short: Option<String>,
    /// The raw text, the sides and the result editor are shown.
    details: bool,
    current: usize,
    ours_view: Entity<EditorState>,
    theirs_view: Entity<EditorState>,
    result: Entity<EditorState>,
    rows: LineDecorationCollection,
    error: Option<String>,
    /// AI suggestions, keyed by the conflict's raw text (indexes move as conflicts are chosen).
    pub(super) ai: Vec<(Vec<u8>, crate::ai::tasks::conflict_hunks::Suggestion)>,
    /// A binary conflict's preview of the current and incoming versions.
    pub(super) preview: Option<super::file_preview::FileView>,
    _sub: Subscription,
}

/// Colours the rows of each conflict in the result.
struct ConflictRows(Vec<(Range<usize>, Region)>);

impl LineDecorationProvider for ConflictRows {
    fn line_decorations(&self, rows: Range<usize>, cx: &App) -> Vec<LineDecoration> {
        let theme = cx.theme();
        let mut out = Vec::new();
        for (range, region) in &self.0 {
            let color = match region {
                Region::Marker => theme.warning.opacity(0.25),
                Region::Ours => theme.success.opacity(0.12),
                Region::Base => theme.muted_foreground.opacity(0.12),
                Region::Theirs => theme.info.opacity(0.12),
            };
            for row in range.start.max(rows.start)..range.end.min(rows.end) {
                out.push(LineDecoration::new(row).with_background(color));
            }
        }
        out
    }
}

/// The two sides' names for the person resolving: during a rebase "ours" is the branch being
/// rebased onto and "theirs" is the user's own commit, the reverse of a merge.
pub(super) fn side_names(
    op: Option<InProgress>,
    branch: Option<&str>,
    theirs_label: Option<&str>,
) -> (String, String) {
    fn label(l: Option<&str>) -> Option<&str> {
        l.filter(|l| !l.is_empty() && *l != "HEAD")
    }
    match op {
        Some(InProgress::Rebase) => (
            s::REBASE_OURS.to_string(),
            match label(theirs_label) {
                Some(l) => crate::msg!("rebase-theirs-commit", commit = l),
                None => s::REBASE_THEIRS.to_string(),
            },
        ),
        _ => {
            let ours = match branch {
                Some(b) => crate::msg!("current-branch-name", branch = b),
                None => s::CURRENT_BRANCH.to_string(),
            };
            let theirs = match (op, label(theirs_label)) {
                (_, Some(l)) if l != "Stashed changes" => l.to_string(),
                (None, _) => s::STASH_THEIRS.to_string(),
                _ => s::INCOMING.to_string(),
            };
            (ours, theirs)
        }
    }
}

/// What git calls the incoming side in the file. A pull writes only the commit's id: that is the
/// branch the commit came from (the server's first), else the short id.
pub(super) fn incoming_label(label: &str, refs: &[Ref], abbrev: usize) -> String {
    let whole_id = label.len() >= 40 && label.bytes().all(|b| b.is_ascii_hexdigit());
    if !whole_id {
        return label.to_string();
    }
    let of = |kind| refs.iter().find(|r| r.kind == kind && r.target == label);
    match of(RefKind::Remote).or_else(|| of(RefKind::Branch)) {
        Some(r) => r.name.clone(),
        None => crate::git::oid::short(label, abbrev).to_string(),
    }
}

/// The bare names the choice buttons carry: "Keep current (main)", "Take incoming (feature)".
/// During a rebase the sides are named as in [`side_names`].
pub(super) fn short_names(
    op: Option<InProgress>,
    branch: Option<&str>,
    theirs_label: Option<&str>,
) -> (Option<String>, Option<String>) {
    if op == Some(InProgress::Rebase) {
        let (o, t) = side_names(op, branch, theirs_label);
        return (Some(o), Some(t));
    }
    let theirs = theirs_label.filter(|l| !l.is_empty() && *l != "HEAD");
    let theirs = match (op, theirs) {
        (_, Some(l)) if l != "Stashed changes" => Some(l.to_string()),
        (None, _) => Some(s::STASH_THEIRS.to_string()),
        _ => None,
    };
    (branch.map(str::to_string), theirs)
}

/// "Keep current (main)", or the bare word when the side has no name.
pub(super) fn choice_label(word: &str, name: Option<&str>) -> String {
    match name {
        Some(n) => format!("{word} ({n})"),
        None => word.to_string(),
    }
}

/// A side's lines for its card: up to `max` lines, then "+N more lines".
pub(super) fn preview(bytes: &[u8], max: usize) -> String {
    let text = String::from_utf8_lossy(bytes).replace("\r\n", "\n");
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return s::CONFLICT_NOTHING.to_string();
    }
    let mut out = lines[..lines.len().min(max)].join("\n");
    if lines.len() > max {
        out.push_str(&format!(
            "\n{}",
            crate::msg!("conflict-more-lines-count", count = lines.len() - max)
        ));
    }
    out
}

fn language_of(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn new_view(path: &str, readonly: bool, window: &mut Window, cx: &mut App) -> Entity<EditorState> {
    let lang = language_of(path);
    cx.new(|cx| {
        let mut st = EditorState::new(window, cx).language(lang);
        st.set_readonly(readonly, cx);
        st
    })
}

impl Tab {
    /// The first file in conflict other than `except`.
    pub(super) fn next_conflicted(&self, except: Option<&str>) -> Option<String> {
        let st = self.repo.as_ref()?.status.as_ref()?;
        st.files
            .iter()
            .filter(|f| matches!(f.state, FileState::Conflicted { .. }))
            .map(|f| f.path.clone())
            .find(|p| Some(p.as_str()) != except)
    }

    /// Opens the conflict editor on `path` (in place of the graph).
    pub(super) fn open_conflict(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.repo.as_ref().map(|s| s.repo.clone()) else {
            return;
        };
        self.close_diff(cx);
        let result = new_view(&path, false, window, cx);
        let rows = result.update(cx, |st, cx| {
            st.create_line_decorations_collection(Rc::new(ConflictRows(Vec::new())), cx)
        });
        let sub = cx.subscribe_in(&result, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.on_result_edited(cx);
            }
        });
        self.conflict = Some(ConflictEditor {
            path: path.clone(),
            conflict: None,
            master: Vec::new(),
            editable: false,
            ours_name: String::new(),
            theirs_name: String::new(),
            ours_short: None,
            theirs_short: None,
            details: false,
            current: 0,
            ours_view: new_view(&path, true, window, cx),
            theirs_view: new_view(&path, true, window, cx),
            result,
            rows,
            error: None,
            ai: Vec::new(),
            preview: None,
            _sub: sub,
        });
        cx.spawn_in(window, async move |this, cx| {
            let p = path.clone();
            let read = async move { repo.conflict(&p).await }.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let op = this.repo.as_ref().and_then(|s| s.in_progress);
                let branch = this
                    .repo
                    .as_ref()
                    .and_then(|s| s.status.as_ref())
                    .and_then(|st| st.branch.head.clone());
                let refs = this.repo.as_ref().map_or(Vec::new(), |s| s.refs.clone());
                let abbrev = this.abbrev();
                let Some(ed) = this.conflict.as_mut().filter(|e| e.path == path) else {
                    return;
                };
                match read {
                    Ok(c) => {
                        let bytes = c.worktree.clone().unwrap_or_default();
                        let doc = Doc::parse(&bytes, c.marker_size);
                        let first = (doc.hunks().next())
                            .map(|h| incoming_label(&h.theirs_label, &refs, abbrev));
                        let (ours, theirs) = side_names(op, branch.as_deref(), first.as_deref());
                        ed.ours_name = ours;
                        ed.theirs_name = theirs;
                        (ed.ours_short, ed.theirs_short) =
                            short_names(op, branch.as_deref(), first.as_deref());
                        ed.editable =
                            c.kind == ConflictKind::Text && conflict::to_display(&bytes).is_some();
                        ed.master = bytes;
                        let binary = c.kind == ConflictKind::Binary;
                        ed.conflict = Some(c);
                        if binary {
                            this.load_file_view(
                                super::file_preview::Target::Conflict(path.clone()),
                                false,
                                true,
                                cx,
                            );
                        }
                        this.show_master(window, cx);
                        this.go_to_conflict(0, window, cx);
                    }
                    Err(e) => ed.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn close_conflict(&mut self, cx: &mut Context<Self>) {
        if self.conflict.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn doc(&self) -> Option<Doc> {
        let ed = self.conflict.as_ref()?;
        Some(Doc::parse(&ed.master, ed.conflict.as_ref()?.marker_size))
    }

    /// Puts the result's bytes into the three panes and colours the conflicts.
    pub(super) fn show_master(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.doc() else {
            return;
        };
        let Some(ed) = self.conflict.as_ref() else {
            return;
        };
        let text = |b: Vec<u8>| {
            conflict::to_display(&b)
                .unwrap_or_else(|| String::from_utf8_lossy(&b).replace("\r\n", "\n"))
        };
        let (ours, theirs, merged) = (
            text(doc.render_as(View::Ours)),
            text(doc.render_as(View::Theirs)),
            text(ed.master.clone()),
        );
        ed.ours_view
            .update(cx, |v, cx| v.set_value(ours, window, cx));
        ed.theirs_view
            .update(cx, |v, cx| v.set_value(theirs, window, cx));
        let editable = ed.editable;
        ed.result.update(cx, |v, cx| {
            v.set_value(merged, window, cx);
            v.set_readonly(!editable, cx);
        });
        ed.rows
            .set_provider(Rc::new(ConflictRows(doc.regions())), cx);
    }

    /// A hand edit in the result: the bytes follow it, untouched lines kept exactly.
    fn on_result_edited(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.conflict.as_mut() else {
            return;
        };
        if !ed.editable {
            return;
        }
        let text = ed.result.read(cx).value();
        ed.master = conflict::apply_edit(&ed.master, &text);
        if let Some(doc) = self.doc() {
            let ed = self.conflict.as_mut().expect("open");
            ed.current = ed.current.min(doc.conflicts().saturating_sub(1));
            ed.rows
                .set_provider(Rc::new(ConflictRows(doc.regions())), cx);
        }
        cx.notify();
    }

    /// Scrolls every pane to conflict `ix`.
    pub(super) fn go_to_conflict(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.doc() else {
            return;
        };
        let n = doc.conflicts();
        let Some(ed) = self.conflict.as_mut() else {
            return;
        };
        if n == 0 {
            ed.current = 0;
            cx.notify();
            return;
        }
        ed.current = ix.min(n - 1);
        let at = |v: View| Position::new(doc.starts(v)[ed.current] as u32, 0);
        let (o, t, m) = (at(View::Ours), at(View::Theirs), at(View::Merged));
        ed.ours_view
            .update(cx, |v, cx| v.set_cursor_position(o, window, cx));
        ed.theirs_view
            .update(cx, |v, cx| v.set_cursor_position(t, window, cx));
        ed.result
            .update(cx, |v, cx| v.set_cursor_position(m, window, cx));
        cx.notify();
    }

    fn step_conflict(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.doc().map_or(0, |d| d.conflicts());
        let Some(ed) = self.conflict.as_ref() else {
            return;
        };
        if n == 0 {
            return;
        }
        let ix = (ed.current as isize + delta).rem_euclid(n as isize) as usize;
        self.go_to_conflict(ix, window, cx);
    }

    /// Resolves the current conflict, then shows the next one.
    fn take(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.conflict.as_ref().map(|e| e.current) else {
            return;
        };
        self.take_at(ix, choice, window, cx);
    }

    /// Resolves conflict `ix` (a card's button), then shows the one now in its place.
    fn take_at(&mut self, ix: usize, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut doc) = self.doc() else {
            return;
        };
        if ix >= doc.conflicts() {
            return;
        }
        let Some(ed) = self.conflict.as_mut() else {
            return;
        };
        doc.resolve(ix, choice);
        ed.master = doc.render();
        self.show_master(window, cx);
        self.go_to_conflict(ix, window, cx);
    }

    /// Runs a resolving write for the open file, remembers it as resolved here (so it can be put
    /// back in conflict before Continue), then opens the next file in conflict, if any.
    pub(super) fn resolve_with<F: Future<Output = Result<(), GitError>> + Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(Repo, String) -> F + Send + 'static,
    ) {
        let Some(path) = self.conflict.as_ref().map(|e| e.path.clone()) else {
            return;
        };
        self.resolve_path(path, window, cx, f);
    }

    pub(super) fn resolve_path<F: Future<Output = Result<(), GitError>> + Send + 'static>(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(Repo, String) -> F + Send + 'static,
    ) {
        let p = path.clone();
        self.doing(s::RESOLVING, "");
        self.run_write(
            window,
            cx,
            move |r| async move { f(r, p).await.map_err(|e| error_text(&e)) },
            move |this, window, cx| {
                if let Some(state) = this.repo.as_mut()
                    && !state.resolved.contains(&path)
                {
                    state.resolved.push(path.clone());
                }
                let was_open = this.conflict.as_ref().is_some_and(|e| e.path == path);
                if was_open {
                    match this.next_conflicted(Some(&path)) {
                        Some(next) => this.open_conflict(next, window, cx),
                        None => this.close_conflict(cx),
                    }
                }
            },
        );
    }

    fn save_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.doc() else {
            return;
        };
        let bytes = doc.render();
        if doc.conflicts() == 0 {
            self.resolve_with(window, cx, move |r, p| async move {
                r.save_resolution(&p, &bytes, true).await
            });
            return;
        }
        self.confirm_as(
            window,
            cx,
            gpui_kit::component::button::ButtonVariant::Primary,
            (s::MARKERS_LEFT_TITLE.get(), s::SAVE_ANYWAY.get()),
            s::MARKERS_LEFT_DESC.to_string(),
            move |this, window, cx| {
                let Some(path) = this.conflict.as_ref().map(|e| e.path.clone()) else {
                    return;
                };
                let bytes = bytes.clone();
                this.doing(s::RESOLVING, "");
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        {
                            r.save_resolution(&path, &bytes, false)
                                .await
                                .map_err(|e| error_text(&e))
                        }
                    },
                    |_, _, _| {},
                );
            },
        );
    }

    /// Puts a file resolved here back in conflict, after a confirm.
    pub(super) fn reopen_conflict(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let desc = format!("{path}\n\n{}", s::REOPEN_DESC);
        self.confirm(
            window,
            cx,
            s::REOPEN_TITLE.get(),
            desc,
            s::REOPEN_OK.get(),
            move |this, window, cx| {
                let p = path.clone();
                let q = path.clone();
                this.doing(s::REOPENING, "");
                this.run_write(
                    window,
                    cx,
                    move |r| async move {
                        let r = &r;
                        r.reopen_conflict(&p).await.map_err(|e| error_text(&e))
                    },
                    move |this, window, cx| {
                        if let Some(state) = this.repo.as_mut() {
                            state.resolved.retain(|x| *x != q);
                        }
                        this.open_conflict(q.clone(), window, cx);
                    },
                );
            },
        );
    }

    pub(super) fn run_merge_tool(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tool) = self.repo.as_ref().and_then(|s| s.merge_tool.clone()) else {
            return;
        };
        self.resolve_path(path, window, cx, move |r, p| async move {
            let (r, p) = (&r, &p);
            r.run_merge_tool(p, &tool).await
        });
    }

    /// The editor in place of the graph.
    pub(super) fn render_conflict(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let busy = self.busy || self.progress.is_some();
        let tool = self.repo.as_ref().and_then(|s| s.merge_tool.clone());
        let doc = self.doc();
        let Some(ed) = self.conflict.as_ref() else {
            return div().into_any_element();
        };
        let path = ed.path.clone();
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                clip("conflict-path", path.clone())
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .when_some(tool, |d, _| {
                let p = path.clone();
                d.child(crate::ui::toolbar::pointer(
                    crate::ui::button::secondary("merge-tool", crate::ui::button::Size::Small)
                        .label(s::OPEN_MERGE_TOOL)
                        .tooltip(s::MERGE_TOOL_TIP)
                        .disabled(busy)
                        .on_click(
                            cx.listener(move |t, _, w, cx| t.run_merge_tool(p.clone(), w, cx)),
                        ),
                    !(busy),
                ))
            })
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::icon("conflict-close", crate::ui::icons::CLOSE, s::CLOSE, false)
                    .on_click(cx.listener(|t, _, _, cx| t.close_conflict(cx))),
                true,
            ));
        let body = match (&ed.error, &ed.conflict) {
            (Some(e), _) => crate::ui::pattern::error(e.clone(), cx).into_any_element(),
            (None, None) => crate::ui::pattern::loading(s::LOADING, cx).into_any_element(),
            (None, Some(c)) if c.kind == ConflictKind::Text => {
                self.render_text_conflict(doc.unwrap_or_default(), busy, cx)
            }
            (None, Some(c)) => self.render_special(c, busy, cx),
        };
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(header)
            .child(div().flex_1().min_h_0().flex().flex_col().child(body))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
mod views;
