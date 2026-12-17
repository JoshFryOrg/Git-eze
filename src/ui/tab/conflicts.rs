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
                Some(l) => format!("{} {l}", s::REBASE_THEIRS),
                None => s::REBASE_THEIRS.to_string(),
            },
        ),
        _ => {
            let ours = match branch {
                Some(b) => format!("{b} ({})", s::CURRENT_BRANCH),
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
            "\n+{} {}",
            lines.len() - max,
            s::CONFLICT_MORE_LINES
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
            let read = cx
                .background_spawn(async move { repo.conflict(&p).await })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let op = this.repo.as_ref().and_then(|s| s.in_progress);
                let branch = this
                    .repo
                    .as_ref()
                    .and_then(|s| s.status.as_ref())
                    .and_then(|st| st.branch.head.clone());
                let Some(ed) = this.conflict.as_mut().filter(|e| e.path == path) else {
                    return;
                };
                match read {
                    Ok(c) => {
                        let bytes = c.worktree.clone().unwrap_or_default();
                        let doc = Doc::parse(&bytes, c.marker_size);
                        let first = doc.hunks().next();
                        let (ours, theirs) = side_names(
                            op,
                            branch.as_deref(),
                            first.map(|h| h.theirs_label.as_str()),
                        );
                        ed.ours_name = ours;
                        ed.theirs_name = theirs;
                        (ed.ours_short, ed.theirs_short) = short_names(
                            op,
                            branch.as_deref(),
                            first.map(|h| h.theirs_label.as_str()),
                        );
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
            (s::MARKERS_LEFT_TITLE, s::SAVE_ANYWAY),
            s::MARKERS_LEFT_DESC.to_string(),
            move |this, window, cx| {
                let Some(path) = this.conflict.as_ref().map(|e| e.path.clone()) else {
                    return;
                };
                let bytes = bytes.clone();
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
            s::REOPEN_TITLE,
            desc,
            s::REOPEN_OK,
            move |this, window, cx| {
                let p = path.clone();
                let q = path.clone();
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

    fn render_text_conflict(&self, doc: Doc, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        use crate::ui::button::{self, Size};
        let theme = cx.theme().clone();
        let ed = self.conflict.as_ref().expect("open");
        let n = doc.conflicts();
        let left = match n {
            0 => s::NO_CONFLICTS_LEFT.to_string(),
            1 => s::CONFLICTS_LEFT_ONE.to_string(),
            n => format!("{n} {}", s::CONFLICTS_LEFT_MANY),
        };
        let keep = choice_label(s::TAKE_OURS, ed.ours_short.as_deref());
        let take = choice_label(s::TAKE_THEIRS, ed.theirs_short.as_deref());
        // One card per conflict: the two versions, then the three choices. Invisible and
        // unusual characters are boxed line by line (N2k) when the setting is on.
        let show_unusual = self.settings.show_unusual_chars;
        let side = |id: (&'static str, usize), title: String, text: String| {
            let lines = text.split('\n').enumerate().map(|(i, l)| {
                crate::ui::unusual::line(
                    format!("{}-{}-u{i}", id.0, id.1),
                    SharedString::from(l.to_string()),
                    Vec::new(),
                    show_unusual,
                    cx,
                )
            });
            let body = div().flex().flex_col().children(lines.collect::<Vec<_>>());
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    clip(id, title)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .p_2()
                        .radius_row()
                        .bg(theme.muted)
                        .text_xs()
                        .font_family(theme.mono_font_family.clone())
                        .overflow_hidden()
                        .child(body),
                )
        };
        let mut cards = div()
            .id("conflict-cards")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .overflow_y_scrollbar();
        if n == 0 {
            cards = cards.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(s::CONFLICTS_ALL_CHOSEN),
            );
        }
        for (ix, h) in doc.hunks().enumerate() {
            let choose = |id: &'static str, label: String, c: Choice| {
                crate::ui::toolbar::pointer(
                    button::secondary((id, ix), Size::Small)
                        .label(label)
                        .disabled(busy)
                        .on_click(cx.listener(move |t, _, w, cx| t.take_at(ix, c, w, cx))),
                    !busy,
                )
            };
            cards = cards.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .radius_box()
                    .border_1()
                    .border_color(if ix == ed.current {
                        theme.warning
                    } else {
                        theme.border
                    })
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!(
                                "{} {} {} {n}",
                                s::CONFLICT_WORD,
                                ix + 1,
                                s::CONFLICT_N_OF
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(side(
                                ("card-ours", ix),
                                ed.ours_name.clone(),
                                preview(&h.ours, 8),
                            ))
                            .child(side(
                                ("card-theirs", ix),
                                ed.theirs_name.clone(),
                                preview(&h.theirs, 8),
                            )),
                    )
                    .children(
                        if show_unusual {
                            crate::app::unusual::layout(&h.ours, &h.theirs)
                        } else {
                            Vec::new()
                        }
                        .into_iter()
                        .map(|l| {
                            div()
                                .text_xs()
                                .text_color(theme.warning)
                                .child(s::unusual_layout(l))
                        }),
                    )
                    .children(
                        ed.ai
                            .iter()
                            .find(|(raw, _)| raw == &h.raw)
                            .map(|(raw, sug)| {
                                let raw = raw.clone();
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(side(
                                        ("card-ai", ix),
                                        if sug.low {
                                            format!(
                                                "{} ({})",
                                                s::AI_SUGGESTED,
                                                s::AI_LOW_CONFIDENCE
                                            )
                                        } else {
                                            s::AI_SUGGESTED.to_string()
                                        },
                                        preview(sug.text.as_bytes(), 8),
                                    ))
                                    .when(!sug.explanation.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_xs()
                                                .text_color(if sug.low {
                                                    theme.warning
                                                } else {
                                                    theme.muted_foreground
                                                })
                                                .child(sug.explanation.clone()),
                                        )
                                    })
                                    .child(
                                        div().flex().child(crate::ui::toolbar::pointer(
                                            button::secondary(("card-ai-accept", ix), Size::Small)
                                                .label(s::AI_ACCEPT)
                                                .disabled(busy)
                                                .on_click(cx.listener(move |t, _, w, cx| {
                                                    t.ai_accept_hunk(&raw, w, cx)
                                                })),
                                            !busy,
                                        )),
                                    )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(choose("card-keep", keep.clone(), Choice::Ours))
                            .child(choose("card-take", take.clone(), Choice::Theirs))
                            .child(choose(
                                "card-both",
                                s::TAKE_BOTH_OURS_FIRST.to_string(),
                                Choice::OursThenTheirs,
                            )),
                    ),
            );
        }
        let path = ed.path.clone();
        let (p1, p2) = (path.clone(), path.clone());
        let status = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if n == 0 { theme.success } else { theme.warning })
                    .child(left),
            )
            .when(n > 0 && self.ai_available(cx), |d| {
                let has = doc
                    .hunks()
                    .any(|h| ed.ai.iter().any(|(raw, _)| raw == &h.raw));
                d.child(crate::ui::toolbar::pointer(
                    button::ghost("conflict-ai", Size::Small)
                        .label(s::AI_SUGGEST)
                        .tooltip(s::AI_SUGGEST_TIP)
                        .disabled(busy)
                        .on_click(cx.listener(|t, _, w, cx| t.ai_suggest_conflict(w, cx))),
                    !busy,
                ))
                .when(has, |d| {
                    d.child(crate::ui::toolbar::pointer(
                        button::secondary("conflict-ai-all", Size::Small)
                            .label(s::AI_RESOLVE_ALL)
                            .disabled(busy)
                            .on_click(cx.listener(|t, _, w, cx| t.ai_resolve_all(w, cx))),
                        !busy,
                    ))
                })
            })
            .child(
                button::ghost("conflict-details", Size::Small)
                    .label(s::SI_DETAILS)
                    .icon(if ed.details {
                        crate::ui::icons::DISCLOSURE_OPEN
                    } else {
                        crate::ui::icons::DISCLOSURE_CLOSED
                    })
                    .on_click(cx.listener(|t, _, _, cx| {
                        if let Some(e) = t.conflict.as_mut() {
                            e.details = !e.details;
                        }
                        cx.notify();
                    })),
            );
        let footer = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(theme.border)
            .child(crate::ui::toolbar::pointer(
                button::primary("save-resolved", Size::Small)
                    .label(s::SAVE_RESOLVED)
                    .disabled(busy)
                    .on_click(cx.listener(|t, _, w, cx| t.save_result(w, cx))),
                !(busy),
            ))
            .child(crate::ui::toolbar::pointer(
                button::secondary("take-ours-file", Size::Small)
                    .label(s::TAKE_OURS_FILE)
                    .tooltip(s::TAKE_FILE_TIP)
                    .disabled(busy)
                    .on_click(cx.listener(move |t, _, w, cx| {
                        t.resolve_path(p1.clone(), w, cx, move |r, p| async move {
                            let (r, p) = (&r, &p);
                            r.take_side(p, Side::Ours).await
                        })
                    })),
                !(busy),
            ))
            .child(crate::ui::toolbar::pointer(
                button::secondary("take-theirs-file", Size::Small)
                    .label(s::TAKE_THEIRS_FILE)
                    .tooltip(s::TAKE_FILE_TIP)
                    .disabled(busy)
                    .on_click(cx.listener(move |t, _, w, cx| {
                        t.resolve_path(p2.clone(), w, cx, move |r, p| async move {
                            let (r, p) = (&r, &p);
                            r.take_side(p, Side::Theirs).await
                        })
                    })),
                !(busy),
            ));
        let mut root = div().size_full().flex().flex_col().child(status);
        root = if ed.details {
            root.child(self.render_conflict_details(&doc, busy, cx))
        } else {
            root.child(cards)
        };
        root.child(footer).into_any_element()
    }

    /// Details: the two sides, the raw result with git's markers (editable for UTF-8 text),
    /// previous / next and the rarer "Keep both, incoming first".
    fn render_conflict_details(&self, doc: &Doc, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        use crate::ui::button::{self, Size};
        let theme = cx.theme().clone();
        let ed = self.conflict.as_ref().expect("open");
        let n = doc.conflicts();
        let has_base = doc.hunks().any(|h| h.base.is_some());
        let pane = |id: &'static str, title: String, view: &Entity<EditorState>| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    clip(id, title)
                        .px_2()
                        .py_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(Editor::new(view).h_full().readonly(true)),
                )
        };
        let sides = div()
            .flex_1()
            .min_h_0()
            .flex()
            .gap_1()
            .px_2()
            .child(pane(
                "ours-title",
                format!("{}: {}", s::OURS, ed.ours_name),
                &ed.ours_view,
            ))
            .child(pane(
                "theirs-title",
                format!("{}: {}", s::THEIRS, ed.theirs_name),
                &ed.theirs_view,
            ));
        let step = |id: &'static str, label: &'static str, d: isize| {
            crate::ui::toolbar::pointer(
                button::secondary(id, Size::Small)
                    .label(label)
                    .disabled(n < 2)
                    .on_click(cx.listener(move |t, _, w, cx| t.step_conflict(d, w, cx))),
                n >= 2,
            )
        };
        let bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .border_t_1()
            .border_b_1()
            .border_color(theme.border)
            .when(n > 0, |d| {
                d.child(div().flex_none().text_xs().child(format!(
                    "{} {} {} {n}",
                    s::CONFLICT_WORD,
                    ed.current + 1,
                    s::CONFLICT_N_OF
                )))
            })
            .child(step("conflict-prev", s::PREV_CONFLICT, -1))
            .child(step("conflict-next", s::NEXT_CONFLICT, 1))
            .child(crate::ui::toolbar::pointer(
                button::secondary("take-both-theirs", Size::Small)
                    .label(s::TAKE_BOTH_THEIRS_FIRST)
                    .disabled(busy || n == 0)
                    .on_click(cx.listener(|t, _, w, cx| t.take(Choice::TheirsThenOurs, w, cx))),
                !busy && n > 0,
            ));
        let result_title = if ed.editable {
            s::RESULT_EDITABLE
        } else {
            s::RESULT_READONLY
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(sides)
            .child(bar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .pt_1()
                    .child(
                        clip("result-title", result_title)
                            .flex_1()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground),
                    )
                    .when(has_base, |d| {
                        d.child(
                            clip("base-note", s::BASE_SHOWN)
                                .flex_shrink(1.)
                                .text_xs()
                                .text_color(theme.muted_foreground),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px_2()
                    .child(Editor::new(&ed.result).h_full().readonly(!ed.editable)),
            )
            .into_any_element()
    }

    /// The card for a conflict that is not about lines of text.
    fn render_special(&self, c: &Conflict, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ed = self.conflict.as_ref().expect("open");
        let path = ed.path.clone();
        let short = |e: &Option<conflict::StageEntry>| {
            e.as_ref()
                .map(|e| e.oid[..e.oid.len().min(10)].to_string())
                .unwrap_or_default()
        };
        let what = match c.kind {
            ConflictKind::DeletedByUs => s::DELETED_BY_US,
            ConflictKind::DeletedByThem => s::DELETED_BY_THEM,
            ConflictKind::AddedByUs => s::ADDED_BY_US,
            ConflictKind::AddedByThem => s::ADDED_BY_THEM,
            ConflictKind::BothDeleted => s::BOTH_DELETED,
            ConflictKind::Binary => s::BINARY_CONFLICT,
            ConflictKind::Submodule => s::SUBMODULE_CONFLICT,
            ConflictKind::Text => "",
        };
        let mut buttons: Vec<AnyElement> = Vec::new();
        let mut add = |id: &'static str, label: String, primary: bool, act: ResolveFn| {
            let p = path.clone();
            buttons.push(
                crate::ui::button::choice(id, primary, crate::ui::button::Size::Small)
                    .label(label)
                    .disabled(busy)
                    .on_click(cx.listener(move |t, _, w, cx| {
                        let act = act.clone();
                        t.resolve_path(p.clone(), w, cx, move |r, p| act(r, p))
                    }))
                    .into_any_element(),
            );
        };
        let keep = |r: Repo, p: String| -> smol::future::Boxed<Result<(), GitError>> {
            Box::pin(async move { r.keep_file(&p).await })
        };
        let delete = |r: Repo, p: String| -> smol::future::Boxed<Result<(), GitError>> {
            Box::pin(async move { r.delete_file(&p).await })
        };
        let ours = |r: Repo, p: String| -> smol::future::Boxed<Result<(), GitError>> {
            Box::pin(async move { r.take_side(&p, Side::Ours).await })
        };
        let theirs = |r: Repo, p: String| -> smol::future::Boxed<Result<(), GitError>> {
            Box::pin(async move { r.take_side(&p, Side::Theirs).await })
        };
        let u = &c.unmerged;
        match c.kind {
            ConflictKind::DeletedByUs
            | ConflictKind::DeletedByThem
            | ConflictKind::AddedByUs
            | ConflictKind::AddedByThem => {
                add("keep-file", s::KEEP_FILE.into(), true, Arc::new(keep));
                add(
                    "delete-file",
                    s::DELETE_FILE.into(),
                    false,
                    Arc::new(delete),
                );
            }
            ConflictKind::BothDeleted => {
                add(
                    "delete-file",
                    s::CONFIRM_DELETED.into(),
                    true,
                    Arc::new(delete),
                );
            }
            ConflictKind::Binary | ConflictKind::Text => {
                add(
                    "take-ours-file",
                    format!("{} ({})", s::TAKE_OURS_FILE, ed.ours_name),
                    false,
                    Arc::new(ours),
                );
                add(
                    "take-theirs-file",
                    format!("{} ({})", s::TAKE_THEIRS_FILE, ed.theirs_name),
                    false,
                    Arc::new(theirs),
                );
            }
            ConflictKind::Submodule => {
                for (id, label, side) in [
                    ("sub-ours", s::TAKE_OURS_COMMIT, &u.ours),
                    ("sub-theirs", s::TAKE_THEIRS_COMMIT, &u.theirs),
                ] {
                    if let Some(e) = side {
                        let oid = e.oid.clone();
                        add(
                            id,
                            format!("{label} {}", short(side)),
                            false,
                            Arc::new(move |r: Repo, p: String| -> smol::future::Boxed<Result<(), GitError>> {
                                let oid = oid.clone();
                                Box::pin(async move { r.take_submodule(&p, &oid).await })
                            }),
                        );
                    }
                }
                if u.ours.is_none() || u.theirs.is_none() {
                    add(
                        "delete-file",
                        s::DELETE_FILE.into(),
                        false,
                        Arc::new(delete),
                    );
                }
            }
        }
        let names = div()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(clip(
                "special-ours",
                format!("{}: {} {}", s::OURS, ed.ours_name, short(&u.ours)),
            ))
            .child(clip(
                "special-theirs",
                format!("{}: {} {}", s::THEIRS, ed.theirs_name, short(&u.theirs)),
            ));
        div()
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().child(format!("{path} {what}")))
            .child(names)
            .when(c.kind == ConflictKind::Submodule, |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(s::SUBMODULE_NOTE),
                )
            })
            .child(div().flex().flex_wrap().gap_2().children(buttons))
            .children(
                ed.preview
                    .as_ref()
                    .filter(|_| c.kind == ConflictKind::Binary)
                    .map(|v| self.render_file_view(v, cx)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{InProgress, choice_label, preview, s, short_names, side_names};

    #[test]
    fn choice_buttons_carry_the_real_branch_names() {
        let (o, t) = short_names(Some(InProgress::Merge), Some("main"), Some("feature"));
        assert_eq!(
            choice_label(s::TAKE_OURS, o.as_deref()),
            "Keep current (main)"
        );
        assert_eq!(
            choice_label(s::TAKE_THEIRS, t.as_deref()),
            "Take incoming (feature)"
        );
        let (o, t) = short_names(Some(InProgress::CherryPick), None, Some("HEAD"));
        assert_eq!((o, t), (None, None));
        assert_eq!(choice_label(s::TAKE_OURS, None), "Keep current");
        let (_, t) = short_names(None, Some("main"), Some("Stashed changes"));
        assert_eq!(t.as_deref(), Some(s::STASH_THEIRS));
        let (o, _) = short_names(Some(InProgress::Rebase), None, Some("abc"));
        assert_eq!(o.as_deref(), Some(s::REBASE_OURS));
    }

    #[test]
    fn previews_are_short() {
        assert_eq!(preview(b"", 3), s::CONFLICT_NOTHING);
        assert_eq!(preview(b"a\r\nb\r\n", 3), "a\nb");
        assert_eq!(preview(b"1\n2\n3\n4\n5\n", 3), "1\n2\n3\n+2 more lines");
    }

    #[test]
    fn names_the_sides_for_each_operation() {
        let (o, t) = side_names(Some(InProgress::Merge), Some("main"), Some("feature"));
        assert_eq!(
            (o.as_str(), t.as_str()),
            ("main (current branch)", "feature")
        );
        let (o, t) = side_names(Some(InProgress::Rebase), None, Some("abc1234 (add x)"));
        assert_eq!(o, s::REBASE_OURS);
        assert_eq!(t, "your commit abc1234 (add x)");
        let (_, t) = side_names(None, Some("main"), Some("Stashed changes"));
        assert_eq!(t, s::STASH_THEIRS);
        let (o, t) = side_names(Some(InProgress::CherryPick), None, None);
        assert_eq!((o.as_str(), t.as_str()), (s::CURRENT_BRANCH, s::INCOMING));
    }
}
