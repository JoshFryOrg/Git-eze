//! Splitting the uncommitted changes into several commits: AI groups them, and this editor
//! (in place of the graph) shows the commits to be made, first at the top, each with its
//! changes, and what stays uncommitted below. The user edits messages, moves changes, joins or
//! leaves out commits, then creates them all with one confirmation. The commits are made by
//! `git::split_commits`; nothing is written before that.

use std::sync::{Arc, Mutex};

use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::input::{InputEvent, TextareaState};
mod views;

use super::ai::{error_words, preview_text};
use super::branches::error_text;
use super::*;
use crate::ai::tasks::split_commits as task;
use crate::ai::{self, Provider as _};
use crate::git::split_commits::{Group, SplitError, Work, carry};

actions!(
    split_editor,
    [
        SplitUp,
        SplitDown,
        SplitMoveUp,
        SplitMoveDown,
        SplitShow,
        SplitNew,
        SplitJoin,
        SplitDrop,
        SplitCreate,
        SplitCancel
    ]
);

pub fn bind_split_keys(cx: &mut App) {
    let ctx = Some("SplitCommits");
    cx.bind_keys([
        KeyBinding::new("up", SplitUp, ctx),
        KeyBinding::new("k", SplitUp, ctx),
        KeyBinding::new("down", SplitDown, ctx),
        KeyBinding::new("j", SplitDown, ctx),
        KeyBinding::new("alt-up", SplitMoveUp, ctx),
        KeyBinding::new("alt-down", SplitMoveDown, ctx),
        KeyBinding::new("space", SplitShow, ctx),
        KeyBinding::new("enter", SplitShow, ctx),
        KeyBinding::new("n", SplitNew, ctx),
        KeyBinding::new("m", SplitJoin, ctx),
        KeyBinding::new("delete", SplitDrop, ctx),
        KeyBinding::new("backspace", SplitDrop, ctx),
        KeyBinding::new(concat!(MOD!(), "-enter"), SplitCreate, ctx),
        KeyBinding::new("escape", SplitCancel, ctx),
    ]);
}

/// A row that can be selected: a commit to be made, or a change (by its number in the work).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Commit(usize),
    Change(usize),
}

/// The commits to be made. A change is in one of them or in none, and moving it never copies
/// or loses it. A commit left empty keeps its message and is not made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Plan {
    pub groups: Vec<Group>,
    /// How many changes there are in all.
    pub total: usize,
}

impl Plan {
    fn home(&self, change: usize) -> Option<usize> {
        self.groups.iter().position(|g| g.changes.contains(&change))
    }

    fn left(&self) -> Vec<usize> {
        (0..self.total)
            .filter(|c| self.home(*c).is_none())
            .collect()
    }

    /// The commits that will be made: those with something in them.
    fn made(&self) -> Vec<Group> {
        let full = self.groups.iter().filter(|g| !g.changes.is_empty());
        full.cloned().collect()
    }

    fn rows(&self) -> Vec<Row> {
        let mut out = Vec::new();
        for (ix, g) in self.groups.iter().enumerate() {
            out.push(Row::Commit(ix));
            out.extend(g.changes.iter().map(|c| Row::Change(*c)));
        }
        out.extend(self.left().into_iter().map(Row::Change));
        out
    }

    /// Puts a change in the commit at `to`, or leaves it uncommitted.
    fn put(&mut self, change: usize, to: Option<usize>) {
        if change >= self.total || to.is_some_and(|t| t >= self.groups.len()) {
            return;
        }
        for g in &mut self.groups {
            g.changes.retain(|c| *c != change);
        }
        if let Some(t) = to {
            self.groups[t].changes.push(change);
            self.groups[t].changes.sort_unstable();
        }
    }

    /// A new commit with only this change, after the one it was in.
    fn put_in_new(&mut self, change: usize) -> usize {
        let at = self.home(change).map_or(self.groups.len(), |g| g + 1);
        self.groups.insert(at, Group::default());
        self.put(change, Some(at));
        at
    }

    /// Joins a commit with the one before it, both messages kept.
    fn join(&mut self, ix: usize) -> bool {
        if ix == 0 || ix >= self.groups.len() {
            return false;
        }
        let g = self.groups.remove(ix);
        let into = &mut self.groups[ix - 1];
        into.changes.extend(g.changes);
        into.changes.sort_unstable();
        let both = [into.message.trim(), g.message.trim()];
        let both: Vec<&str> = both.into_iter().filter(|m| !m.is_empty()).collect();
        into.message = both.join("\n\n");
        true
    }

    /// Moves a commit, or a change to the commit before or after (after the last it is left
    /// uncommitted). The row to select next.
    fn step(&mut self, row: Row, down: bool) -> Row {
        let next = |ix: usize| if down { ix + 1 } else { ix.wrapping_sub(1) };
        match row {
            Row::Commit(ix) if ix < self.groups.len() && next(ix) < self.groups.len() => {
                self.groups.swap(ix, next(ix));
                Row::Commit(next(ix))
            }
            Row::Change(c) => {
                let end = self.groups.len();
                let to = next(self.home(c).unwrap_or(end));
                if to <= end {
                    self.put(c, (to < end).then_some(to));
                }
                row
            }
            _ => row,
        }
    }
}

/// The editor's state. Per window (it is a view of the repo), so it lives on the `Tab`.
pub(super) struct SplitEditor {
    pub work: Arc<Work>,
    pub plan: Plan,
    pub at: Row,
    /// The change whose lines are shown under it.
    pub open: Option<usize>,
    pub message: Entity<TextareaState>,
    pub focus: FocusHandle,
    _sub: Subscription,
}

impl SplitEditor {
    /// The commit whose message the box edits: the selected one, or the selected change's.
    fn group(&self) -> Option<usize> {
        match self.at {
            Row::Commit(ix) => Some(ix),
            Row::Change(c) => self.plan.home(c),
        }
        .filter(|ix| *ix < self.plan.groups.len())
    }
}

/// What asking came to: the commits suggested, and what it cost.
type Suggested = (Vec<Group>, Option<f64>);

/// The changes as they are after a stop, with what is still to be made of them.
type Rest = (Work, Vec<Group>);

fn split_words(e: &SplitError) -> String {
    match e {
        SplitError::Unfinished => s::SC_UNFINISHED.into(),
        SplitError::Conflicts => s::SC_CONFLICTS.into(),
        SplitError::Nothing => s::SC_NOTHING.into(),
        SplitError::Changed => s::SC_CHANGED.into(),
        SplitError::NoMessage(_) => s::SC_WRITE_MESSAGE.into(),
        SplitError::Git(e) => error_text(e),
        other => other.to_string(),
    }
}

impl Tab {
    pub(super) fn on_ai_split_commits(
        &mut self,
        _: &crate::ui::keymap::AiSplitCommits,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.ai_available(cx) {
            self.ai_split_commits(window, cx);
        }
    }

    /// Reads all uncommitted changes through the privacy filter, shows what would go, asks,
    /// and opens the editor on the answer.
    pub(super) fn ai_split_commits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.progress.is_some() || self.split.is_some() {
            return;
        }
        let settings = crate::ui::app_state::settings(cx).clone();
        let log = self.log.clone();
        self.doing(s::READING_CHANGES, "");
        self.run_write_with(
            window,
            cx,
            move |repo| async move {
                let work = repo.read_work().await.map_err(|e| split_words(&e))?;
                if work.changes.is_empty() {
                    return Err(s::SC_NOTHING.to_string());
                }
                let prefs = settings.repo(&repo.root).ai;
                let conventional = ai::conventional(&settings.ai, &prefs);
                let limits = ai::context::Limits::default();
                let input = task::gather(&repo, &work, &limits, conventional)
                    .await
                    .map_err(|e| error_text(&e))?;
                if input.offered.is_empty() {
                    return Err(s::SC_NOT_SENT.to_string());
                }
                let ready = ai::ready(&settings, Some(&repo.root), &log)
                    .await
                    .map_err(|e| error_words(&e))?;
                let seen = settings.ai.seen(ready.provider.kind());
                Ok((ready, work, input, !seen || !prefs.preview_seen))
            },
            |this, (ready, work, input, first), window, cx| {
                let asked = Arc::new((ready, Arc::new(work), input));
                // Always shown: this sends work nobody chose to stage, which an earlier yes to
                // sending the staged changes does not cover.
                let kind = asked.0.provider.kind();
                let notice = first.then(|| s::ai_notice(s::SC_NOTICE, kind));
                let text = preview_text(&asked.2.prepared, notice);
                let full = task::request(&asked.2).input;
                this.ai_preview_dialog(window, cx, kind, (text, full), move |this, window, cx| {
                    this.ai_preview_seen(kind, cx);
                    this.ai_ask_for_split(asked.clone(), window, cx);
                });
            },
        );
    }

    fn ai_ask_for_split(
        &mut self,
        asked: Arc<(ai::Ready, Arc<Work>, task::Input)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer: Arc<Mutex<Option<Suggested>>> = Arc::default();
        let slot = answer.clone();
        let work = asked.1.clone();
        self.run_long_full(
            s::SC_ASKING,
            window,
            cx,
            move |_, progress| async move {
                let (ready, _, input) = &*asked;
                let out = ready
                    .provider
                    .run(&task::request(input), &mut |_| {}, &progress)
                    .await
                    .map_err(|e| error_words(&e))?;
                let groups = task::parse(&out.json, &input.offered).map_err(|e| error_words(&e))?;
                let cost = out.cost_usd.filter(|_| ready.sign_in.bills_by_key());
                *slot.lock().map_err(|e| e.to_string())? = Some((groups, cost));
                Ok(())
            },
            move |this, window, cx| {
                if let Some((groups, cost)) = answer.lock().ok().and_then(|mut a| a.take()) {
                    this.open_split(work, groups, window, cx);
                    this.ai_cost_notice(cost, cx);
                }
            },
            |this, e, _, cx| {
                this.op_error = Some(e);
                cx.notify();
            },
        );
    }

    pub(super) fn open_split(
        &mut self,
        work: Arc<Work>,
        groups: Vec<Group>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let message = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8));
        let _sub = cx.subscribe_in(
            &message,
            window,
            |this: &mut Self, input, ev: &InputEvent, _, cx| {
                if !matches!(ev, InputEvent::Change) {
                    return;
                }
                let text = input.read(cx).value().to_string();
                if let Some(ed) = this.split.as_mut()
                    && let Some(g) = ed.group()
                {
                    ed.plan.groups[g].message = text;
                    cx.notify();
                }
            },
        );
        let focus = cx.focus_handle();
        self.close_diff(cx);
        self.split = Some(SplitEditor {
            plan: Plan {
                groups,
                total: work.changes.len(),
            },
            work,
            at: Row::Commit(0),
            open: None,
            message,
            focus: focus.clone(),
            _sub,
        });
        window.focus(&focus, cx);
        self.show_split_message(window, cx);
        cx.notify();
    }

    fn close_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.split = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Puts the selected commit's message into the box.
    fn show_split_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.split.as_ref() else {
            return;
        };
        if let Some(g) = ed.group() {
            let text = ed.plan.groups[g].message.clone();
            let input = ed.message.clone();
            input.update(cx, |i, cx| i.set_value(text, window, cx));
        }
    }

    /// Every change to the plan and the selection; none while the commits are being made.
    pub(super) fn split_edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut SplitEditor),
    ) {
        if self.busy {
            return;
        }
        if let Some(ed) = self.split.as_mut() {
            f(ed);
            self.show_split_message(window, cx);
            cx.notify();
        }
    }

    fn split_select(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.split_edit(window, cx, |ed| {
            let rows = ed.plan.rows();
            let at = rows.iter().position(|r| *r == ed.at).unwrap_or(0);
            let to = if down { at + 1 } else { at.saturating_sub(1) };
            if let Some(r) = rows.get(to) {
                ed.at = *r;
            }
        });
    }

    fn split_step(&mut self, row: Row, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.split_edit(window, cx, |ed| ed.at = ed.plan.step(row, down));
    }

    fn split_show(&mut self, change: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.split_edit(window, cx, |ed| {
            ed.at = Row::Change(change);
            ed.open = (ed.open != Some(change)).then_some(change);
        });
    }

    pub(super) fn split_put(
        &mut self,
        change: usize,
        to: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.split_edit(window, cx, |ed| {
            ed.plan.put(change, to);
            ed.at = Row::Change(change);
        });
    }

    fn split_new(&mut self, change: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.split_edit(window, cx, |ed| {
            ed.at = Row::Commit(ed.plan.put_in_new(change));
        });
    }

    fn split_join(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.split_edit(window, cx, |ed| {
            if ed.plan.join(ix) {
                ed.at = Row::Commit(ix - 1);
            }
        });
    }

    fn split_drop(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.split_edit(window, cx, |ed| {
            if ix < ed.plan.groups.len() {
                ed.plan.groups.remove(ix);
                let near = Row::Commit(ix.min(ed.plan.groups.len().saturating_sub(1)));
                let rows = ed.plan.rows();
                let next = rows.iter().find(|r| **r == near).or(rows.first());
                ed.at = next.copied().unwrap_or(near);
            }
        });
    }

    /// "Create commits": one confirmation, then all of them.
    pub(super) fn split_create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(ed) = self.split.as_ref() else {
            return;
        };
        let groups = ed.plan.made();
        if let Err(e) = crate::git::split_commits::check(&groups, ed.plan.total) {
            self.op_error = Some(split_words(&e));
            if let SplitError::NoMessage(_) = e {
                let bare = |g: &Group| !g.changes.is_empty() && g.message.trim().is_empty();
                let ix = ed.plan.groups.iter().position(bare).unwrap_or(0);
                self.split_edit(window, cx, |ed| ed.at = Row::Commit(ix));
            }
            cx.notify();
            return;
        }
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::SC_CONFIRM_TITLE.get(), s::SC_CREATE.get()),
            s::sc_confirm(groups.len(), ed.plan.left().len()),
            |this, window, cx| this.make_split(window, cx),
        );
    }

    /// Makes the commits. When it stops early the editor stays, with what is still to be made
    /// over the changes as they are then, so no message typed is lost.
    fn make_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.split.as_ref() else {
            return;
        };
        let (work, plan) = (ed.work.clone(), ed.plan.clone());
        let rest: Arc<Mutex<Option<Rest>>> = Arc::default();
        let slot = rest.clone();
        self.run_long_full(
            s::SC_CREATING,
            window,
            cx,
            move |repo, progress| async move {
                let groups = plan.made();
                let (made, why) = match repo.commit_groups(&work, &groups, &progress).await {
                    Ok(m) => match m.stopped {
                        None => return Ok(()),
                        Some(e) => {
                            let n = m.commits.len();
                            (n, s::sc_stopped(n, groups.len(), &error_text(&e)))
                        }
                    },
                    Err(e) => (0, split_words(&e)),
                };
                if let Ok(now) = repo.read_work().await {
                    let mut full = 0;
                    let mut still = plan.groups;
                    still.retain(|g| {
                        full += usize::from(!g.changes.is_empty());
                        g.changes.is_empty() || full > made
                    });
                    let still = carry(&work, &now, &still);
                    *slot.lock().map_err(|e| e.to_string())? = Some((now, still));
                }
                Err(why)
            },
            |this, window, cx| this.close_split(window, cx),
            move |this, why, window, cx| {
                this.op_error = Some(why);
                if let Some((now, still)) = rest.lock().ok().and_then(|mut r| r.take()) {
                    if now.changes.is_empty() {
                        this.close_split(window, cx);
                    } else {
                        this.open_split(Arc::new(now), still, window, cx);
                    }
                }
                cx.notify();
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{Group, Plan, Row};

    fn plan(groups: &[(&str, &[usize])], total: usize) -> Plan {
        let one = |(m, c): &(&str, &[usize])| Group {
            message: m.to_string(),
            changes: c.to_vec(),
        };
        Plan {
            groups: groups.iter().map(one).collect(),
            total,
        }
    }

    #[test]
    fn a_change_is_always_in_one_place() {
        let mut p = plan(&[("A", &[0, 2]), ("B", &[1])], 4);
        assert_eq!(p.left(), [3]);
        assert_eq!(p.step(Row::Change(2), true), Row::Change(2));
        assert_eq!(p, plan(&[("A", &[0]), ("B", &[1, 2])], 4));
        p.step(Row::Change(2), true);
        assert_eq!(p.left(), [2, 3]);
        p.step(Row::Change(2), true); // Already last.
        p.step(Row::Change(3), false);
        assert_eq!(p, plan(&[("A", &[0]), ("B", &[1, 3])], 4));
        p.step(Row::Change(0), false); // Already first.
        p.put(9, Some(0));
        p.put(0, Some(7));
        assert_eq!(p, plan(&[("A", &[0]), ("B", &[1, 3])], 4));
        assert_eq!(p.put_in_new(0), 1);
        assert_eq!(p, plan(&[("A", &[]), ("", &[0]), ("B", &[1, 3])], 4));
        assert_eq!(p.made().len(), 2, "an empty one keeps its message, unmade");
        assert_eq!(p.step(Row::Commit(0), true), Row::Commit(1));
        assert!(p.join(1) && !p.join(0));
        assert!(p.join(1));
        assert_eq!(p, plan(&[("A\n\nB", &[0, 1, 3])], 4));
        let rows = [0, 1, 3, 2].map(Row::Change);
        assert_eq!(p.rows()[1..], rows);
    }
}
