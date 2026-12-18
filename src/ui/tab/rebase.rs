//! Interactive rebase: the editor that replaces the graph (a row per commit, newest at the top,
//! with its action, drag or Alt+Up / Alt+Down to move, a message box for a reword or a squash
//! group), and the one-click rewrites built on the same machinery (edit an older commit's
//! message, move a commit up or down, squash selected commits, cherry-pick several). The rebase
//! itself is `Repo::interactive_rebase`; a stop (edit, conflicts) is handled by the paused-
//! operation banner's Continue / Skip / Abort.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::radio::{Radio, RadioGroup};

use super::branches::error_text;
use super::history::Explained;
use super::*;
use crate::git::rebase::{
    self, Base, RangeProblem, RebaseRange, TodoAction, TodoError, TodoItem, shortcuts,
};
use crate::ui::zoom::px;

actions!(
    rebase_editor,
    [
        RebaseSelectUp,
        RebaseSelectDown,
        RebaseMoveUp,
        RebaseMoveDown,
        SetPick,
        SetReword,
        SetEdit,
        SetSquash,
        SetFixup,
        SetDrop,
        StartRebase,
        CancelRebase
    ]
);

pub fn bind_rebase_keys(cx: &mut App) {
    let ctx = Some("Rebase");
    cx.bind_keys([
        KeyBinding::new("up", RebaseSelectUp, ctx),
        KeyBinding::new("k", RebaseSelectUp, ctx),
        KeyBinding::new("down", RebaseSelectDown, ctx),
        KeyBinding::new("j", RebaseSelectDown, ctx),
        KeyBinding::new("alt-up", RebaseMoveUp, ctx),
        KeyBinding::new("alt-down", RebaseMoveDown, ctx),
        KeyBinding::new("p", SetPick, ctx),
        KeyBinding::new("r", SetReword, ctx),
        KeyBinding::new("e", SetEdit, ctx),
        KeyBinding::new("s", SetSquash, ctx),
        KeyBinding::new("f", SetFixup, ctx),
        KeyBinding::new("d", SetDrop, ctx),
        KeyBinding::new(concat!(MOD!(), "-enter"), StartRebase, ctx),
        KeyBinding::new("escape", CancelRebase, ctx),
    ]);
}

/// The editor's state. Per window (it is a view of the repo), so it lives on the `Tab`.
pub(super) struct RebaseEditor {
    base: Base,
    /// What the base is called on screen (a short id, a branch, or "the first commit").
    base_label: String,
    /// Oldest first, as git's todo; shown newest first.
    items: Vec<TodoItem>,
    /// Index into `items`.
    selected: usize,
    pushed: bool,
    message: Entity<TextareaState>,
    focus: FocusHandle,
    /// "Suggest a plan with AI" (D8: only when AI is available and there is a base to name).
    ai: Option<super::ai_assist::Assist>,
    /// Claude's plan, shown until the user uses or dismisses it.
    plan: Option<Vec<plan::Step>>,
    _sub: Subscription,
}

use crate::ai::tasks::rebase_plan as plan;

/// Claude's plan applied to the list: the plan's order, its actions, a reword's message and a
/// squash group's message on the group's first row. A suggested drop stays a pick (the user's
/// choice). `None` when the plan does not name every row exactly once.
fn apply_plan(items: &[TodoItem], steps: &[plan::Step]) -> Option<Vec<TodoItem>> {
    if steps.len() != items.len() {
        return None;
    }
    let mut out: Vec<TodoItem> = Vec::with_capacity(items.len());
    for st in steps {
        let mut it = items
            .iter()
            .find(|i| i.commit.id.starts_with(&st.id) || st.id.starts_with(&i.commit.id))?
            .clone();
        if out.iter().any(|o| o.commit.id == it.commit.id) {
            return None;
        }
        it.action = match st.action {
            plan::Action::Pick => TodoAction::Pick,
            plan::Action::Reword => TodoAction::Reword,
            plan::Action::Squash => TodoAction::Squash,
            plan::Action::Fixup => TodoAction::Fixup,
        };
        it.new_message = None;
        match (st.action, &st.message) {
            (plan::Action::Reword, Some(m)) => it.new_message = Some(m.clone()),
            (plan::Action::Squash | plan::Action::Fixup, Some(m)) => {
                if let Some(leader) = out
                    .iter_mut()
                    .rev()
                    .find(|o| !matches!(o.action, TodoAction::Squash | TodoAction::Fixup))
                {
                    leader.new_message = Some(m.clone());
                }
            }
            _ => {}
        }
        out.push(it);
    }
    Some(out)
}

/// A row being dragged: its index in `items`, and what the drag shows.
#[derive(Clone)]
struct DraggedRow {
    ix: usize,
    text: SharedString,
}

impl Render for DraggedRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_2()
            .py_1()
            .radius_box()
            .border_1()
            .border_color(theme.border)
            .bg(theme.list_active)
            .text_sm()
            .text_color(theme.foreground)
            .child(self.text.clone())
    }
}

fn action_label(a: TodoAction) -> (&'static str, &'static str) {
    match a {
        TodoAction::Pick => (s::ACTION_PICK, s::ACTION_PICK_TIP),
        TodoAction::Reword => (s::ACTION_REWORD, s::ACTION_REWORD_TIP),
        TodoAction::Edit => (s::ACTION_EDIT, s::ACTION_EDIT_TIP),
        TodoAction::Squash => (s::ACTION_SQUASH, s::ACTION_SQUASH_TIP),
        TodoAction::Fixup => (s::ACTION_FIXUP, s::ACTION_FIXUP_TIP),
        TodoAction::Drop => (s::ACTION_DROP, s::ACTION_DROP_TIP),
    }
}

fn todo_error_text(e: TodoError) -> &'static str {
    match e {
        TodoError::Empty => s::REBASE_NOTHING,
        TodoError::FoldsFirst => s::REBASE_FOLDS_FIRST,
        TodoError::AllDropped => s::REBASE_ALL_DROPPED,
        TodoError::EmptyMessage => s::REBASE_EMPTY_MESSAGE,
    }
}

fn range_problem_text(p: RangeProblem) -> &'static str {
    match p {
        RangeProblem::NotOnBranch => s::REBASE_NOT_ON_BRANCH,
        RangeProblem::Nothing => s::REBASE_NOTHING,
    }
}

impl RebaseEditor {
    /// The kept commit and the squashes and fixups after it that `ix` belongs to, as a range of
    /// `items`; `None` for a dropped commit.
    fn group_of(&self, ix: usize) -> Option<std::ops::Range<usize>> {
        let items = &self.items;
        if items[ix].action == TodoAction::Drop {
            return None;
        }
        let mut start = ix;
        while items[start].action.folds() {
            // Step back over drops to the commit this one folds into.
            let mut j = start;
            loop {
                if j == 0 {
                    return None;
                }
                j -= 1;
                if items[j].action != TodoAction::Drop {
                    break;
                }
            }
            start = j;
        }
        let mut end = start + 1;
        while end < items.len()
            && (items[end].action.folds() || items[end].action == TodoAction::Drop)
        {
            end += 1;
        }
        Some(start..end)
    }

    /// The row whose message the box edits for the selected row: a reword, or the kept commit of
    /// a group that has a squash. `None` when the selected row's message does not change.
    fn message_target(&self) -> Option<usize> {
        let ix = self.selected;
        let group = self.group_of(ix)?;
        let leader = group.start;
        let kept: Vec<TodoItem> = self.items[group.clone()]
            .iter()
            .filter(|i| i.action != TodoAction::Drop)
            .cloned()
            .collect();
        let has_squash = kept.iter().any(|i| i.action == TodoAction::Squash);
        if has_squash || self.items[leader].action == TodoAction::Reword {
            Some(leader)
        } else {
            None
        }
    }

    /// The message the box shows for `leader`: the typed one, else what the group would end with.
    fn message_for(&self, leader: usize) -> String {
        if let Some(m) = &self.items[leader].new_message {
            return m.clone();
        }
        let group = self.group_of(leader).unwrap_or(leader..leader + 1);
        let kept: Vec<TodoItem> = self.items[group]
            .iter()
            .filter(|i| i.action != TodoAction::Drop)
            .cloned()
            .collect();
        rebase::group_message(&kept).unwrap_or_else(|| self.items[leader].commit.message.clone())
    }
}

impl Tab {
    // Opening the editor

    /// Reads the commits after `base` and runs `then` with them; a refusal is said in plain words.
    /// A range with merges is refused: these one-step rewrites would flatten them unasked.
    fn with_range(
        &mut self,
        base: Base,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, RebaseRange, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.load_range(base, false, window, cx, then);
    }

    /// As [`Tab::with_range`]; `merges_ok` lets a range with merges through (the list editor,
    /// which asks whether to keep or flatten them).
    fn load_range(
        &mut self,
        base: Base,
        merges_ok: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, RebaseRange, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(state) = self.repo.as_ref() else {
            return;
        };
        if state.in_progress.is_some() {
            self.op_error = Some(s::REBASE_IN_PROGRESS.into());
            cx.notify();
            return;
        }
        let repo = state.repo.clone();
        cx.spawn_in(window, async move |this, cx| {
            let range = async move { repo.rebase_range(&base).await }.await;
            let _ = this.update_in(cx, |this, window, cx| match range {
                Err(e) => {
                    this.op_error = Some(error_text(&e));
                    cx.notify();
                }
                Ok(Err(p)) => {
                    this.op_error = Some(range_problem_text(p).into());
                    cx.notify();
                }
                Ok(Ok(r)) if r.merges > 0 && !merges_ok => {
                    this.op_error = Some(s::REBASE_MERGES.into());
                    cx.notify();
                }
                Ok(Ok(r)) => then(this, r, window, cx),
            });
        })
        .detach();
    }

    /// "Interactive rebase from here": the commits after `id`.
    pub(super) fn rebase_from_here(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let label = self.describe(&id);
        self.open_rebase(Base::Commit(id), label, window, cx);
    }

    /// "Rebase current branch onto this interactively": the branch's own commits, onto `branch`.
    pub(super) fn rebase_onto_interactive(
        &mut self,
        branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_rebase(Base::Onto(branch.clone()), branch, window, cx);
    }

    fn open_rebase(
        &mut self,
        base: Base,
        base_label: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let b = base.clone();
        self.load_range(b, true, window, cx, move |this, range, window, cx| {
            if range.merges > 0 {
                this.ask_keep_merges(base, base_label, range, window, cx);
            } else {
                this.show_rebase_editor(base, base_label, range, window, cx);
            }
        });
    }

    /// The range has merge commits: ask once whether to keep them (`--rebase-merges`, no list)
    /// or flatten them into a straight line (the list, merges left out).
    fn ask_keep_merges(
        &mut self,
        base: Base,
        base_label: String,
        range: RebaseRange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keep = std::rc::Rc::new(std::cell::Cell::new(true));
        let weak = cx.entity().downgrade();
        let n = range.merges;
        let body_keep = keep.clone();
        let ok_keep = keep.clone();
        crate::ui::modal::ask(
            window,
            cx,
            crate::ui::modal::Ask {
                title: s::REBASE_MERGES_TITLE.into(),
                ok: s::CONTINUE.into(),
                main: crate::ui::modal::Main::Primary,
            },
            move |_, _| {
                let k = body_keep.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(crate::ui::modal::text(s::rebase_merges_found(n)))
                    .child(
                        RadioGroup::vertical("rebase-merges")
                            .child(Radio::new("rebase-merges-keep").label(s::REBASE_KEEP_MERGES))
                            .child(Radio::new("rebase-merges-flatten").label(s::REBASE_FLATTEN))
                            .selected_index(Some(if k.get() { 0 } else { 1 }))
                            .on_click(move |ix: &usize, window, _| {
                                k.set(*ix == 0);
                                window.refresh();
                            }),
                    )
                    .into_any_element()
            },
            None,
            move |window, cx| {
                let keep = ok_keep.get();
                let (base, base_label, range) = (base.clone(), base_label.clone(), range.clone());
                let _ = weak.update(cx, |this, cx| {
                    if keep {
                        this.run_keep_merges(base, range.pushed, window, cx);
                    } else {
                        this.show_rebase_editor(base, base_label, range, window, cx);
                    }
                });
            },
        );
    }

    /// Rebases keeping the merges, asking first as any rebase does when it rewrites pushed
    /// commits or sets uncommitted changes aside.
    fn run_keep_merges(
        &mut self,
        base: Base,
        pushed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dirty = self.has_changes();
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let base = base.clone();
            this.run_write(
                window,
                cx,
                move |r| async move {
                    let r = &r;
                    r.rebase_keeping_merges(&base, dirty)
                        .await
                        .explained(r)
                        .await
                },
                |_, _, _| {},
            );
        };
        let mut why = Vec::new();
        if pushed {
            why.push(s::REBASE_PUSHED);
        }
        if dirty {
            why.push(s::REBASE_DIRTY);
        }
        if why.is_empty() {
            go(self, window, cx);
        } else {
            let variant = if pushed {
                ButtonVariant::Danger
            } else {
                ButtonVariant::Primary
            };
            self.confirm_as(
                window,
                cx,
                variant,
                (s::REBASE_CONFIRM_TITLE, s::REBASE_CONFIRM_OK),
                why.join(" "),
                go,
            );
        }
    }

    /// Opens the list editor over `range`.
    fn show_rebase_editor(
        &mut self,
        base: Base,
        base_label: String,
        range: RebaseRange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = self;
        {
            let message = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8));
            let sub = cx.subscribe_in(
                &message,
                window,
                |this: &mut Self, input, ev: &InputEvent, _, cx| {
                    if !matches!(ev, InputEvent::Change) {
                        return;
                    }
                    let text = input.read(cx).value().to_string();
                    if let Some(ed) = this.rebase.as_mut()
                        && let Some(t) = ed.message_target()
                    {
                        ed.items[t].new_message = Some(text);
                    }
                },
            );
            let focus = cx.focus_handle();
            let n = range.commits.len();
            let rev = match &base {
                Base::Commit(id) => Some(id.clone()),
                Base::Onto(b) => Some(b.clone()),
                Base::Root => None,
            };
            let ai = rev.filter(|_| this.ai_available(cx)).map(|rev| {
                super::ai_assist::Assist::new(move |ws, me, window, cx| {
                    ws.ai_rebase_plan(rev.clone(), me, window, cx)
                })
            });
            this.rebase = Some(RebaseEditor {
                ai,
                plan: None,
                base,
                base_label,
                items: range.commits.into_iter().map(TodoItem::pick).collect(),
                selected: n - 1,
                pushed: range.pushed,
                message,
                focus: focus.clone(),
                _sub: sub,
            });
            this.close_diff(cx);
            window.focus(&focus, cx);
            this.sync_message_box(window, cx);
            cx.notify();
        }
    }

    fn close_rebase(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rebase = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Puts the selected row's message into the box (when it has one).
    fn sync_message_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.rebase.as_ref() else {
            return;
        };
        if let Some(t) = ed.message_target() {
            let text = ed.message_for(t);
            let input = ed.message.clone();
            input.update(cx, |i, cx| i.set_value(text, window, cx));
        }
    }

    // Editing

    fn rebase_edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut RebaseEditor),
    ) {
        if let Some(ed) = self.rebase.as_mut() {
            f(ed);
            self.sync_message_box(window, cx);
            cx.notify();
        }
    }

    fn set_action(&mut self, a: TodoAction, window: &mut Window, cx: &mut Context<Self>) {
        self.rebase_edit(window, cx, |ed| {
            let ix = ed.selected;
            ed.items[ix].action = a;
        });
    }

    /// Moves the row at `from` to `to` (indices into `items`), keeping it selected.
    fn move_row(&mut self, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.rebase_edit(window, cx, |ed| {
            if from >= ed.items.len() || to >= ed.items.len() || from == to {
                return;
            }
            let item = ed.items.remove(from);
            ed.items.insert(to, item);
            ed.selected = to;
        });
    }

    /// Moves the selected row newer (`up`, shown higher) or older.
    fn move_selected(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.rebase.as_ref() else {
            return;
        };
        let from = ed.selected;
        let to = if up { from + 1 } else { from.wrapping_sub(1) };
        if to < ed.items.len() {
            self.move_row(from, to, window, cx);
        }
    }

    fn select_row(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.rebase_edit(window, cx, |ed| {
            if up && ed.selected + 1 < ed.items.len() {
                ed.selected += 1;
            } else if !up && ed.selected > 0 {
                ed.selected -= 1;
            }
        });
    }

    fn start_rebase(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.rebase.as_ref() else {
            return;
        };
        if let Err(e) = rebase::build(&ed.items) {
            self.op_error = Some(todo_error_text(e).into());
            cx.notify();
            return;
        }
        let (base, items, pushed) = (ed.base.clone(), ed.items.clone(), ed.pushed);
        self.run_rebase(base, items, pushed, window, cx);
    }

    /// Runs a prepared rebase, asking first when it rewrites pushed commits or has to set
    /// uncommitted changes aside.
    fn run_rebase(
        &mut self,
        base: Base,
        items: Vec<TodoItem>,
        pushed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Err(e) = rebase::build(&items) {
            self.op_error = Some(todo_error_text(e).into());
            cx.notify();
            return;
        }
        let dirty = self.has_changes();
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let (base, items) = (base.clone(), items.clone());
            this.run_write(
                window,
                cx,
                move |r| async move {
                    let r = &r;
                    {
                        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                        r.interactive_rebase(&base, &items, &exe, dirty)
                            .await
                            .explained(r)
                            .await
                    }
                },
                |this, window, cx| this.close_rebase(window, cx),
            );
            // A stop (edit, conflicts) is handled by the banner, so the editor closes either way.
            this.rebase = None;
        };
        let mut why = Vec::new();
        if pushed {
            why.push(s::REBASE_PUSHED);
        }
        if dirty {
            why.push(s::REBASE_DIRTY);
        }
        if why.is_empty() {
            go(self, window, cx);
        } else {
            let variant = if pushed {
                ButtonVariant::Danger
            } else {
                ButtonVariant::Primary
            };
            self.confirm_as(
                window,
                cx,
                variant,
                (s::REBASE_CONFIRM_TITLE, s::REBASE_CONFIRM_OK),
                why.join(" "),
                go,
            );
        }
    }

    // The one-click rewrites

    /// The base `back` commits below `id` along first parents, from the loaded graph: the root
    /// when the walk runs out of parents.
    fn base_below(&self, id: &str, back: usize) -> Base {
        let mut cur = id.to_string();
        for _ in 0..back {
            match self.commit_by_id(&cur) {
                Some(c) => match c.parents.first() {
                    Some(p) => cur = p.clone(),
                    None => return Base::Root,
                },
                None => return Base::Commit(format!("{id}{}", "^".repeat(back))),
            }
        }
        Base::Commit(cur)
    }

    /// Edits an older commit's message (the latest one uses `reword_head`, which keeps staged
    /// work out).
    pub(super) fn reword_older(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let base = self.base_below(&id, 1);
        let b = base.clone();
        self.with_range(b, window, cx, move |this, range, window, cx| {
            let message = range
                .commits
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.message.clone())
                .unwrap_or_default();
            let (summary, body) = super::staging::split_message(&message);
            let (base, id, commits, pushed) =
                (base.clone(), id.clone(), range.commits, range.pushed);
            this.prompt(
                window,
                cx,
                s::EDIT_MESSAGE_TITLE,
                vec![(s::SUMMARY, summary), (s::DESCRIPTION, body)],
                s::SAVE,
                move |this, v, w, cx| {
                    if v[0].is_empty() {
                        this.op_error = Some(s::NEED_SUMMARY.into());
                        cx.notify();
                        return;
                    }
                    let msg = if v[1].is_empty() {
                        v[0].clone()
                    } else {
                        format!("{}\n\n{}", v[0], v[1])
                    };
                    let items = shortcuts::reword(&commits, &id, &msg);
                    this.run_rebase(base.clone(), items, pushed, w, cx);
                },
            );
        });
    }

    pub(super) fn move_commit_up(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let base = self.base_below(&id, 1);
        self.move_commit(base, id, true, window, cx);
    }

    pub(super) fn move_commit_down(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let base = self.base_below(&id, 2);
        self.move_commit(base, id, false, window, cx);
    }

    fn move_commit(
        &mut self,
        base: Base,
        id: String,
        newer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let b = base.clone();
        self.with_range(
            b,
            window,
            cx,
            move |this, range, window, cx| match shortcuts::move_one(&range.commits, &id, newer) {
                Some(items) => this.run_rebase(base, items, range.pushed, window, cx),
                None => {
                    this.op_error = Some(s::REBASE_NOTHING.into());
                    cx.notify();
                }
            },
        );
    }

    /// The marked commits, oldest first (by their place in the graph).
    fn marked_oldest_first(&self) -> Vec<String> {
        let Some(state) = self.repo.as_ref() else {
            return Vec::new();
        };
        let mut pos: Vec<(usize, String)> = self
            .marked
            .iter()
            .filter_map(|id| {
                state
                    .commits
                    .iter()
                    .position(|c| &c.id == id)
                    .map(|p| (p, id.clone()))
            })
            .collect();
        pos.sort_by_key(|p| std::cmp::Reverse(p.0));
        pos.into_iter().map(|(_, id)| id).collect()
    }

    pub(super) fn cherry_pick_marked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.marked_oldest_first();
        if ids.is_empty() {
            return;
        }
        let any_merge = ids
            .iter()
            .any(|id| self.commit_by_id(id).is_some_and(|c| c.parents.len() > 1));
        self.marked.clear();
        self.run_write(
            window,
            cx,
            move |r| async move {
                let r = &r;
                r.cherry_pick(&ids, any_merge).await.explained(r).await
            },
            |_, _, _| {},
        );
    }

    pub(super) fn squash_marked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.marked_oldest_first();
        let Some(oldest) = ids.first().cloned() else {
            return;
        };
        let base = self.base_below(&oldest, 1);
        let b = base.clone();
        self.with_range(b, window, cx, move |this, range, window, cx| {
            if shortcuts::squash(&range.commits, &ids, "x").is_none() {
                this.op_error = Some(s::SQUASH_NOT_NEXT.into());
                cx.notify();
                return;
            }
            let joined = shortcuts::squash_message(&range.commits, &ids);
            let (summary, body) = super::staging::split_message(&joined);
            let (base, ids, commits, pushed) =
                (base.clone(), ids.clone(), range.commits, range.pushed);
            this.prompt(
                window,
                cx,
                s::SQUASH_TITLE,
                vec![(s::SUMMARY, summary), (s::DESCRIPTION, body)],
                s::SQUASH_OK,
                move |this, v, w, cx| {
                    if v[0].is_empty() {
                        this.op_error = Some(s::NEED_SUMMARY.into());
                        cx.notify();
                        return;
                    }
                    let msg = if v[1].is_empty() {
                        v[0].clone()
                    } else {
                        format!("{}\n\n{}", v[0], v[1])
                    };
                    if let Some(items) = shortcuts::squash(&commits, &ids, &msg) {
                        this.marked.clear();
                        this.run_rebase(base.clone(), items, pushed, w, cx);
                    }
                },
            );
        });
    }

    // The view

    /// Sends the range's subjects and file counts; the plan shows over the list until used.
    fn ai_rebase_plan(
        &mut self,
        rev: String,
        me: super::ai_assist::Assist,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.assist_run(
            me,
            window,
            cx,
            move |repo| async move {
                let commits = plan::gather(&repo, &rev)
                    .await
                    .map_err(|e| error_text(&e))?;
                if commits.is_empty() {
                    return Err(s::AI_NO_COMMITS.into());
                }
                let req = plan::request(&commits);
                Ok((
                    req,
                    super::ai_assist::Sends::Only(s::AI_REBASE_SENDS),
                    commits,
                ))
            },
            |v, commits| async move { plan::parse(&v, &commits) },
            |ws, steps, cost, _, cx| {
                if let Some(ed) = ws.rebase.as_mut() {
                    ed.plan = Some(steps);
                }
                ws.ai_cost_notice(cost, cx);
                cx.notify();
            },
        );
    }

    /// "Use this plan": the list takes Claude's order and actions. Nothing runs until Start.
    fn use_rebase_plan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.rebase.as_mut() else {
            return;
        };
        let Some(steps) = ed.plan.take() else {
            return;
        };
        match apply_plan(&ed.items, &steps) {
            Some(items) => {
                ed.selected = items.len().saturating_sub(1);
                ed.items = items;
            }
            None => self.op_error = Some(s::AI_PLAN_CHANGED.into()),
        }
        self.sync_message_box(window, cx);
        cx.notify();
    }

    /// Claude's plan over the list: one line per step with its reason, and Use / Dismiss.
    fn render_rebase_plan(&self, ed: &RebaseEditor, cx: &mut Context<Self>) -> Option<AnyElement> {
        let steps = ed.plan.as_ref()?;
        let theme = cx.theme().clone();
        let lines = steps.iter().rev().enumerate().map(|(i, st)| {
            let subject = ed
                .items
                .iter()
                .find(|it| it.commit.id.starts_with(&st.id) || st.id.starts_with(&it.commit.id))
                .map(|it| it.commit.subject.clone())
                .unwrap_or_default();
            let word = match st.action {
                plan::Action::Pick => s::ACTION_PICK,
                plan::Action::Reword => s::ACTION_REWORD,
                plan::Action::Squash => s::ACTION_SQUASH,
                plan::Action::Fixup => s::ACTION_FIXUP,
            };
            let mut text = format!("{word}: {subject}");
            if let Some(m) = &st.message {
                text.push_str(&format!(" -> {m}"));
            }
            if st.drop_suggested {
                text.push_str(&format!(" ({})", s::AI_PLAN_DROP));
            }
            if !st.reason.is_empty() {
                text.push_str(&format!(". {}", st.reason));
            }
            clip(("rebase-plan-step", i), text)
                .text_xs()
                .text_color(theme.muted_foreground)
        });
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(s::AI_PLAN_TITLE),
                )
                .children(lines)
                .child(
                    crate::ui::pattern::dialog_footer()
                        .child(
                            crate::ui::button::secondary(
                                "rebase-plan-dismiss",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::AI_PLAN_DISMISS)
                            .on_click(cx.listener(|t, _, _, cx| {
                                if let Some(ed) = t.rebase.as_mut() {
                                    ed.plan = None;
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            crate::ui::button::primary(
                                "rebase-plan-use",
                                crate::ui::button::Size::Small,
                            )
                            .label(s::AI_PLAN_USE)
                            .on_click(cx.listener(|t, _, w, cx| t.use_rebase_plan(w, cx))),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_rebase(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let busy = self.busy || self.progress.is_some();
        let Some(ed) = self.rebase.as_ref() else {
            return div().into_any_element();
        };
        let n = ed.items.len();
        let title = format!(
            "{}: {} {} {}",
            s::REBASE_TITLE,
            n,
            s::REBASE_ONTO,
            ed.base_label
        );
        let title = if matches!(ed.base, Base::Root) {
            format!("{}: {n}", s::REBASE_TITLE)
        } else {
            title
        };
        let target = ed.message_target();
        let squash_box = target.is_some_and(|t| {
            ed.group_of(t)
                .is_some_and(|g| ed.items[g].iter().any(|i| i.action == TodoAction::Squash))
        });
        let weak = cx.entity().downgrade();
        let rows: Vec<AnyElement> = (0..n)
            .rev()
            .map(|ix| self.rebase_row(ed, ix, &weak, &theme, cx))
            .collect();
        let warnings: Vec<&'static str> = [
            ed.pushed.then_some(s::REBASE_PUSHED),
            self.has_changes().then_some(s::REBASE_DIRTY),
        ]
        .into_iter()
        .flatten()
        .collect();
        let message = ed.message.clone();
        let plan_view = self.render_rebase_plan(ed, cx);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        clip("rebase-title", title)
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::secondary(
                            "rebase-cancel",
                            crate::ui::button::Size::Small,
                        )
                        .label(s::CANCEL)
                        .on_click(cx.listener(|t, _, w, cx| t.close_rebase(w, cx))),
                        true,
                    ))
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::primary("rebase-start", crate::ui::button::Size::Small)
                            .label(s::REBASE_START)
                            .disabled(busy)
                            .on_click(cx.listener(|t, _, w, cx| t.start_rebase(w, cx))),
                        !(busy),
                    )),
            )
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(clip("rebase-help", s::REBASE_HELP)),
            )
            .children(ed.ai.as_ref().map(|a| {
                div().px_3().pb_1().child(a.render(
                    "rebase-ai",
                    s::AI_REBASE_PLAN,
                    s::AI_REBASE_TIP,
                    weak.clone(),
                    &theme,
                ))
            }))
            .children(plan_view)
            .children(warnings.into_iter().enumerate().map(|(i, w)| {
                crate::ui::pattern::banner(crate::ui::pattern::Tone::Warning, cx)
                    .child(clip(("rebase-warn", i), w))
            }))
            .child(
                div()
                    .id("rebase-list")
                    .track_focus(&ed.focus)
                    .key_context("Rebase")
                    .on_action(
                        cx.listener(|t, _: &RebaseSelectUp, w, cx| t.select_row(true, w, cx)),
                    )
                    .on_action(
                        cx.listener(|t, _: &RebaseSelectDown, w, cx| t.select_row(false, w, cx)),
                    )
                    .on_action(
                        cx.listener(|t, _: &RebaseMoveUp, w, cx| t.move_selected(true, w, cx)),
                    )
                    .on_action(
                        cx.listener(|t, _: &RebaseMoveDown, w, cx| t.move_selected(false, w, cx)),
                    )
                    .on_action(
                        cx.listener(|t, _: &SetPick, w, cx| t.set_action(TodoAction::Pick, w, cx)),
                    )
                    .on_action(cx.listener(|t, _: &SetReword, w, cx| {
                        t.set_action(TodoAction::Reword, w, cx)
                    }))
                    .on_action(
                        cx.listener(|t, _: &SetEdit, w, cx| t.set_action(TodoAction::Edit, w, cx)),
                    )
                    .on_action(cx.listener(|t, _: &SetSquash, w, cx| {
                        t.set_action(TodoAction::Squash, w, cx)
                    }))
                    .on_action(
                        cx.listener(|t, _: &SetFixup, w, cx| {
                            t.set_action(TodoAction::Fixup, w, cx)
                        }),
                    )
                    .on_action(
                        cx.listener(|t, _: &SetDrop, w, cx| t.set_action(TodoAction::Drop, w, cx)),
                    )
                    .on_action(cx.listener(|t, _: &StartRebase, w, cx| t.start_rebase(w, cx)))
                    .on_action(cx.listener(|t, _: &CancelRebase, w, cx| t.close_rebase(w, cx)))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .children(rows),
            )
            .when_some(target, |d, _| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(theme.border)
                        .child(div().text_xs().child(if squash_box {
                            s::REBASE_MESSAGE_SQUASH
                        } else {
                            s::REBASE_MESSAGE
                        }))
                        .child(Textarea::new(&message)),
                )
            })
            .into_any_element()
    }

    fn rebase_row(
        &self,
        ed: &RebaseEditor,
        ix: usize,
        weak: &WeakEntity<Tab>,
        theme: &gpui_kit::component::Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let item = &ed.items[ix];
        let selected = ed.selected == ix;
        let (label, tip) = action_label(item.action);
        let dropped = item.action == TodoAction::Drop;
        let folds = item.action.folds();
        let text: SharedString = format!(
            "{} {}",
            &item.commit.id[..8.min(item.commit.id.len())],
            item.commit.subject
        )
        .into();
        let menu_weak = weak.clone();
        let action_menu = move |mut m: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>| {
            for a in TodoAction::ALL {
                let (l, _) = action_label(a);
                let w = menu_weak.clone();
                m = m.item(crate::ui::menus::item(l).on_click(move |_, window, cx| {
                    let _ = w.update(cx, |t, cx| {
                        if let Some(ed) = t.rebase.as_mut() {
                            ed.selected = ix;
                        }
                        t.set_action(a, window, cx);
                    });
                }));
            }
            m
        };
        div()
            .id(("rebase-row", ix))
            .h(px(super::row_height(cx.theme()) + 4.))
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .overflow_hidden()
            .cursor_pointer()
            .when(selected, |d| d.bg(theme.list_active))
            .when(!selected, |d| d.hover(|s| s.bg(theme.list_hover)))
            .on_click(cx.listener(move |t, _, w, cx| {
                let focus = t.rebase.as_ref().map(|e| e.focus.clone());
                t.rebase_edit(w, cx, |ed| ed.selected = ix);
                if let Some(f) = focus {
                    w.focus(&f, cx);
                }
            }))
            .on_drag(
                DraggedRow {
                    ix,
                    text: text.clone(),
                },
                |d, _, _, cx| cx.new(|_| d.clone()),
            )
            .drag_over::<DraggedRow>(|st, _, _, cx| st.bg(cx.theme().drop_target))
            .on_drop(cx.listener(move |t, d: &DraggedRow, w, cx| t.move_row(d.ix, ix, w, cx)))
            .child(
                div()
                    .flex_none()
                    .text_color(theme.muted_foreground)
                    .child("⋮⋮"),
            )
            .child(
                div().flex_none().w(px(96.)).child(
                    crate::ui::button::split(("rebase-action", ix), crate::ui::button::Size::Small)
                        .button(
                            crate::ui::button::split_part(("rebase-action-b", ix))
                                .label(label)
                                .tooltip(tip),
                        )
                        .dropdown_menu(crate::ui::menus::full(action_menu)),
                ),
            )
            .when(folds, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_color(theme.muted_foreground)
                        .child("↓"),
                )
            })
            .child(
                div()
                    .flex_none()
                    .w(px(64.))
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(item.commit.id[..8.min(item.commit.id.len())].to_string()),
            )
            .child(
                clip(("rebase-subject", ix), item.commit.subject.clone())
                    .flex_1()
                    .when(dropped, |d| {
                        d.line_through().text_color(theme.muted_foreground)
                    }),
            )
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::ghost(("rebase-up", ix), crate::ui::button::Size::Small)
                    .label("↑")
                    .tooltip(s::REBASE_MOVE_UP)
                    .disabled(ix + 1 >= ed.items.len())
                    .on_click(cx.listener(move |t, _, w, cx| t.move_row(ix, ix + 1, w, cx))),
                !(ix + 1 >= ed.items.len()),
            ))
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::ghost(("rebase-down", ix), crate::ui::button::Size::Small)
                    .label("↓")
                    .tooltip(s::REBASE_MOVE_DOWN)
                    .disabled(ix == 0)
                    .on_click(cx.listener(move |t, _, w, cx| {
                        if ix > 0 {
                            t.move_row(ix, ix - 1, w, cx)
                        }
                    })),
                !(ix == 0),
            ))
            .into_any_element()
    }
}

/// The items for one commit's right-click menu that need the rebase machinery.
pub(super) fn commit_rebase_items(
    menu: PopupMenu,
    weak: &WeakEntity<Tab>,
    id: &str,
    is_head: bool,
    is_root: bool,
) -> PopupMenu {
    let action = |label: &'static str, f: fn(&mut Tab, String, &mut Window, &mut Context<Tab>)| {
        super::commit_action(weak, label, id, f)
    };
    menu.item(action(s::REBASE_FROM_HERE, Tab::rebase_from_here).disabled(is_head))
        .item(action(s::MOVE_UP_MENU, Tab::move_commit_up).disabled(is_head))
        .item(action(s::MOVE_DOWN_MENU, Tab::move_commit_down).disabled(is_root))
}

/// Cherry-pick and squash of the marked commits, when two or more are marked.
pub(super) fn commit_marked_items(
    mut menu: PopupMenu,
    weak: &WeakEntity<Tab>,
    marked: usize,
) -> PopupMenu {
    if marked >= 2 {
        let (w1, w2) = (weak.clone(), weak.clone());
        menu = menu
            .separator()
            .item(
                crate::ui::menus::item(format!("{} ({marked})", s::CHERRY_PICK_N)).on_click(
                    move |_, window, cx| {
                        let _ = w1.update(cx, |t, cx| t.cherry_pick_marked(window, cx));
                    },
                ),
            )
            .item(
                crate::ui::menus::item(format!("{} ({marked})", s::SQUASH_N)).on_click(
                    move |_, window, cx| {
                        let _ = w2.update(cx, |t, cx| t.squash_marked(window, cx));
                    },
                ),
            );
    }
    menu
}

#[cfg(test)]
mod plan_tests {
    use super::{apply_plan, plan};
    use crate::git::rebase::{RebaseCommit, TodoAction, TodoItem};

    fn item(id: &str) -> TodoItem {
        TodoItem::pick(RebaseCommit {
            id: format!("{id}0000000"),
            subject: format!("s{id}"),
            message: format!("s{id}"),
        })
    }

    fn step(id: &str, action: plan::Action, message: Option<&str>) -> plan::Step {
        plan::Step {
            id: id.into(),
            action,
            message: message.map(str::to_string),
            drop_suggested: false,
            reason: String::new(),
        }
    }

    #[test]
    fn a_plan_reorders_and_sets_actions_and_messages() {
        let items = [item("a"), item("b"), item("c")];
        let steps = [
            step("c", plan::Action::Reword, Some("New c")),
            step("a", plan::Action::Pick, None),
            step("b", plan::Action::Squash, Some("A and b")),
        ];
        let out = apply_plan(&items, &steps).unwrap();
        let ids: Vec<&str> = out.iter().map(|i| &i.commit.id[..1]).collect();
        assert_eq!(ids, ["c", "a", "b"]);
        assert_eq!(out[0].new_message.as_deref(), Some("New c"));
        assert_eq!(out[1].new_message.as_deref(), Some("A and b"));
        assert_eq!(out[2].action, TodoAction::Squash);
    }

    #[test]
    fn a_plan_that_misses_or_repeats_a_row_is_refused() {
        let items = [item("a"), item("b")];
        assert!(apply_plan(&items, &[step("a", plan::Action::Pick, None)]).is_none());
        let twice = [
            step("a", plan::Action::Pick, None),
            step("a", plan::Action::Pick, None),
        ];
        assert!(apply_plan(&items, &twice).is_none());
        let unknown = [
            step("a", plan::Action::Pick, None),
            step("z", plan::Action::Pick, None),
        ];
        assert!(apply_plan(&items, &unknown).is_none());
    }
}
