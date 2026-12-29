//! Saved flows (`app::flows`, `decisions/release-flows.md`): the list, the preview that asks for a
//! flow's values and shows every step before anything runs, and what is said when one ends.

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use std::sync::Arc;

use super::branches::error_text;
use super::*;
use crate::app::flows::file::{self, FileError, Loaded, REPO_FILE};
use crate::app::flows::plan::{Asked, Place, Plan, PlanError, Planned};
use crate::app::flows::run::{Ended, NotStarted, StepError, Watch};
use crate::app::flows::{Flow, Owner, run, values};
use crate::app::unusual::plain;
use crate::forge::Forge;
use crate::git::branch_ops::PullMode;
use crate::ui::button::{self, Size};
use crate::ui::modal::{Ask, Main, ask, ask_checked};
use crate::ui::pattern;
use crate::ui::zoom::px;

/// What planning and running need from the tab, taken once.
#[derive(Clone)]
struct Ground {
    repo: Repo,
    own: Option<PathBuf>,
    forge: Option<Arc<dyn Forge>>,
    /// The repository's name on its server.
    on_server: String,
    pull_mode: PullMode,
}

impl Ground {
    fn place(&self) -> Place<'_> {
        Place {
            repo: &self.repo,
            own: self.own.as_deref(),
            forge: self.forge.as_deref().map(|f| (f, &*self.on_server)),
            pull_mode: self.pull_mode,
        }
    }
}

/// The preview while it is open.
pub(super) struct Preview {
    ground: Ground,
    owner: Owner,
    flow: Flow,
    fields: Vec<(String, Entity<InputState>)>,
    /// `None` while the steps are worked out.
    plan: Option<Result<Plan, String>>,
    /// Said above the steps, when they are shown for a second time.
    note: Option<&'static str>,
    round: u64,
    _subs: Vec<Subscription>,
}

impl Preview {
    fn new(
        ground: Ground,
        owner: Owner,
        flow: Flow,
        (given, note): (Vec<(String, String)>, Option<&'static str>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut fields = Vec::new();
        let mut _subs = Vec::new();
        for name in values::names(&flow.steps) {
            let typed = given.iter().find(|(n, _)| *n == name);
            let typed = typed.map(|(_, v)| v.clone()).unwrap_or_default();
            let field = cx.new(|cx| InputState::new(window, cx).default_value(typed));
            _subs.push(
                cx.subscribe(&field, |this: &mut Self, _, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Change) {
                        this.work_out(cx);
                    }
                }),
            );
            fields.push((name, field));
        }
        let mut this = Self {
            ground,
            owner,
            flow,
            fields,
            plan: None,
            note,
            round: 0,
            _subs,
        };
        if given.is_empty() && !this.fields.is_empty() {
            this.suggest(window, cx);
        }
        this.work_out(cx);
        this
    }

    fn asked(&self, cx: &App) -> Asked {
        let typed =
            |(n, f): &(String, Entity<InputState>)| (n.clone(), f.read(cx).value().to_string());
        Asked {
            owner: self.owner,
            name: self.flow.name.clone(),
            values: self.fields.iter().map(typed).collect(),
        }
    }

    /// Plans again from the flow file and the repository as they are now.
    fn work_out(&mut self, cx: &mut Context<Self>) {
        self.round += 1;
        let (round, ground, asked) = (self.round, self.ground.clone(), self.asked(cx));
        // The steps shown stay until the new ones are known, but can't be run meanwhile.
        cx.spawn(async move |this, cx| {
            let plan = ground.place().plan(&asked).await.map_err(|e| said(&e));
            let _ = this.update(cx, |this, cx| {
                if this.round == round {
                    this.plan = Some(plan);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Fills in the next version where a tag's name asks for one, unless something was typed.
    fn suggest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let repo = self.ground.repo.clone();
        cx.spawn_in(window, async move |this, cx| {
            let refs = repo.refs().await.unwrap_or_default();
            let tags = refs.into_iter().filter(|r| r.kind == RefKind::Tag);
            let tags: Vec<String> = tags.map(|r| r.name).collect();
            let _ = this.update_in(cx, |this, window, cx| {
                for (name, field) in this.fields.clone() {
                    let next = values::suggestion(&this.flow.steps, &name, &tags);
                    if let Some(next) = next.filter(|_| field.read(cx).value().is_empty()) {
                        field.update(cx, |f, cx| f.set_value(next, window, cx));
                    }
                }
                this.work_out(cx);
            });
        })
        .detach();
    }

    /// The plan on screen, or why there is nothing to run yet.
    fn ready(&self, cx: &App) -> Result<(Asked, Plan), String> {
        let asked = self.asked(cx);
        match &self.plan {
            None => Err(s::FLOW_READING.into()),
            Some(Err(e)) => Err(e.clone()),
            // Typed a moment ago: the steps on screen are not these values' yet.
            Some(Ok(p)) => match values::check(&self.flow.steps, &asked.values) {
                Ok(v) if v == p.values => Ok((asked, p.clone())),
                Ok(_) => Err(s::FLOW_READING.into()),
                Err(e) => Err(sentence(&e.to_string())),
            },
        }
    }

    #[cfg(test)]
    pub(super) fn type_in(
        &mut self,
        ix: usize,
        text: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = self.fields[ix].1.clone();
        field.update(cx, |f, cx| f.set_value(text, window, cx));
        self.work_out(cx);
    }

    #[cfg(test)]
    pub(super) fn lines(&self) -> Vec<String> {
        let steps = self.plan.iter().flatten().flat_map(|p| &p.steps);
        steps.map(|s| s.command.clone()).collect()
    }
}

/// A lower layer's reason as a sentence of its own.
fn sentence(t: &str) -> String {
    let mut c = t.chars();
    let first = c.next().map(|f| f.to_uppercase().to_string());
    let mut t = first.unwrap_or_default() + c.as_str();
    if !t.ends_with(['.', '!', '?']) {
        t.push('.');
    }
    t
}

fn said(e: &PlanError) -> String {
    match e {
        PlanError::Git(e) => error_text(e),
        e => sentence(&e.to_string()),
    }
}

/// One step: its number, what it does, the command under it, and `mark` after a run.
fn step_row(ix: usize, p: &Planned, mark: Option<&s::FlowMark>, cx: &App) -> Div {
    let theme = cx.theme();
    let colour = match mark {
        Some(s::FlowMark::Failed(_)) => theme.danger,
        Some(s::FlowMark::Done) => theme.success,
        _ => theme.muted_foreground,
    };
    let what = s::flow_act(&p.act, p.branch.as_deref().unwrap_or_default());
    div()
        .flex()
        .gap_2()
        .child(
            div()
                .flex_none()
                .w(px(20.))
                .text_color(theme.muted_foreground)
                .child(format!("{}.", ix + 1)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(plain(&what))
                .child(
                    div()
                        .text_xs()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(theme.muted_foreground)
                        .child(plain(&p.command)),
                )
                .children(mark.map(|m| {
                    div()
                        .text_xs()
                        .text_color(colour)
                        .whitespace_normal()
                        .child(s::flow_mark(m))
                })),
        )
}

fn step_list(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap_2()
        .max_h(px(420.))
        .overflow_y_scroll()
        .text_sm()
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fields = self.fields.iter().map(|(name, field)| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_xs().child(plain(name)))
                .child(Input::new(field))
        });
        let steps: Vec<Div> = match &self.plan {
            Some(Ok(p)) => p.steps.iter().enumerate().collect::<Vec<_>>(),
            _ => Vec::new(),
        }
        .into_iter()
        .map(|(i, p)| step_row(i, p, None, cx))
        .collect();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .text_sm()
            .children(
                self.note
                    .map(|n| div().text_color(cx.theme().warning).child(n)),
            )
            .children(fields)
            .when(self.plan.is_none(), |d| {
                d.child(pattern::loading(s::FLOW_READING, cx))
            })
            .child(step_list("flow-steps").children(steps))
    }
}

/// The dialog listing the flows, as both files were read.
struct Lists {
    mine: Result<Loaded, FileError>,
    shared: Result<Loaded, FileError>,
}

impl Tab {
    /// The person's own flow file (a test's own when it names one).
    pub(super) fn own_flows(&self) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(f) = &self.test_flows {
            return Some(f.clone());
        }
        file::own_file()
    }

    pub(super) fn read_own_flows(&self) -> Result<Loaded, FileError> {
        file::load_own(&self.own_flows().ok_or(FileError::NoFolder)?)
    }

    fn ground(&self, cx: &App) -> Option<Ground> {
        let st = self.repo.as_ref()?;
        Some(Ground {
            repo: st.repo.clone(),
            own: self.own_flows(),
            forge: self.gh(cx),
            on_server: st.forge.repo.clone(),
            pull_mode: self.settings.pull_mode,
        })
    }

    pub(super) fn say_error(&mut self, text: String, cx: &mut Context<Self>) {
        self.op_error = Some(text);
        cx.notify();
    }

    /// "Saved flows": the person's own, then the repository's.
    pub(super) fn open_flows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.root() else {
            return;
        };
        let lists = Lists {
            mine: self.read_own_flows(),
            shared: file::load_repo(&root),
        };
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let mut body = step_list("flow-list");
            let none = |l: &Result<Loaded, FileError>| matches!(l, Ok(l) if l.flows.is_empty());
            if none(&lists.mine) && none(&lists.shared) {
                let muted = cx.theme().muted_foreground;
                body = body.child(div().text_color(muted).child(s::FLOWS_NONE));
            }
            let groups = [
                (Owner::Mine, s::FLOWS_MINE, &lists.mine),
                (Owner::Repository, s::FLOWS_REPO, &lists.shared),
            ];
            for (owner, title, read) in groups {
                match read {
                    Err(e) => {
                        let why = s::flow_file_bad(owner, &e.to_string());
                        body = body.child(pattern::error(why, cx));
                    }
                    Ok(l) if l.flows.is_empty() => {}
                    Ok(l) => {
                        let rows = l.flows.iter().enumerate();
                        body = body
                            .child(pattern::heading(title))
                            .children(rows.map(|(i, f)| flow_row(&weak, owner, i, f)));
                    }
                }
            }
            let new = weak.clone();
            let can_add = lists.mine.is_ok();
            dialog.title(s::FLOWS_TITLE).w(px(560.)).child(body).footer(
                pattern::dialog_footer()
                    .when(can_add, |d| {
                        d.child(
                            button::secondary("flow-new", Size::Regular)
                                .label(s::FLOW_NEW)
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    let _ = new.update(cx, |t, cx| t.edit_flow(None, w, cx));
                                }),
                        )
                    })
                    .child(
                        button::primary("flows-close", Size::Regular)
                            .label(s::CLOSE)
                            .on_click(|_, w, cx| w.close_dialog(cx)),
                    ),
            )
        });
    }

    /// What a row's "More actions" does.
    fn flow_action(&mut self, act: RowAct, flow: Flow, w: &mut Window, cx: &mut Context<Self>) {
        match act {
            RowAct::Edit => self.edit_flow(Some(flow.name), w, cx),
            RowAct::Share => self.share_flow(&flow, w, cx),
            RowAct::Remove => {
                let name = flow.name.clone();
                self.confirm(
                    w,
                    cx,
                    s::FLOW_REMOVE_TITLE.get(),
                    plain(&name),
                    s::FLOW_REMOVE_GO.get(),
                    move |this, w, cx| {
                        this.change_own(w, cx, |all| all.retain(|f| f.name != name));
                    },
                );
            }
            RowAct::Copy => {
                self.change_own(w, cx, move |all| {
                    let taken = |n: &str| all.iter().any(|f| file::same(&f.name, n));
                    let mut name = flow.name.clone();
                    let mut n = 2;
                    while taken(&name) {
                        name = format!("{} ({n})", flow.name);
                        n += 1;
                    }
                    all.push(Flow { name, ..flow });
                });
            }
        }
    }

    /// Changes the person's own flows, then shows the list again. A flow that can't be saved
    /// changes nothing and says why.
    pub(super) fn change_own(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Vec<Flow>),
    ) {
        let saved = self.read_own_flows().and_then(|read| {
            let mut all = read.flows.clone();
            change(&mut all);
            let path = self.own_flows().ok_or(FileError::NoFolder)?;
            file::save_own(&path, &all, &read)
        });
        match saved {
            Ok(()) => self.open_flows(window, cx),
            Err(e) => self.say_error(s::flow_file_bad(Owner::Mine, &e.to_string()), cx),
        }
    }

    /// Says what is written and what is left out, then writes the repository's flow file.
    pub(super) fn share_flow(&mut self, flow: &Flow, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.root() else {
            return;
        };
        let bad = |e: &FileError| s::flow_file_bad(Owner::Repository, &e.to_string());
        let sharing = match file::sharing(&root, flow) {
            Ok(s) => s,
            Err(e) => return self.say_error(bad(&e), cx),
        };
        let left_out: Vec<String> = flow
            .steps
            .iter()
            .filter(|s| !s.git_only())
            .map(|s| plain(&super::flow_editor::step_words(s)))
            .collect();
        let name = plain(&flow.name);
        let body = s::flow_share_body(&name, REPO_FILE, &left_out, sharing.replaces);
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::FLOW_SHARE_TITLE.get(), s::FLOW_SHARE_GO.get()),
            body,
            move |this, _, cx| match file::share(&root, &sharing) {
                Ok(()) => {
                    this.op_notice = Some(s::flow_shared(REPO_FILE));
                    this.refresh_soon(cx);
                    cx.notify();
                }
                Err(e) => this.say_error(bad(&e), cx),
            },
        );
    }

    /// Asks for the flow's values and shows every step; "Run flow" runs exactly what is shown.
    fn preview_flow(
        &mut self,
        owner: Owner,
        flow: Flow,
        again: (Vec<(String, String)>, Option<&'static str>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ground) = self.ground(cx) else {
            return;
        };
        let title = s::flow_run_title(&plain(&flow.name));
        let view = cx.new(|cx| Preview::new(ground.clone(), owner, flow, again, window, cx));
        #[cfg(test)]
        {
            self.flow_preview = Some(view.clone());
        }
        let first = view.read(cx).fields.first();
        let focus = first.map(|(_, f)| f.read(cx).focus_handle(cx));
        let (shown, checked) = (view.clone(), view.clone());
        let weak = cx.entity().downgrade();
        ask_checked(
            window,
            cx,
            Ask {
                title: title.into(),
                ok: s::FLOW_RUN_GO.into(),
                main: Main::Primary,
            },
            move |_, _| shown.clone().into_any_element(),
            focus,
            move |cx| checked.read(cx).ready(cx).err().map(Into::into),
            move |window, cx| {
                let v = view.read(cx);
                if let Ok((asked, plan)) = v.ready(cx) {
                    let (ground, flow) = (v.ground.clone(), v.flow.clone());
                    let _ = weak.update(cx, |t, cx| {
                        t.run_flow(ground, flow, (asked, plan), window, cx);
                    });
                }
            },
        );
    }

    fn run_flow(
        &mut self,
        ground: Ground,
        flow: Flow,
        (asked, plan): (Asked, Plan),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.progress.is_some() || self.busy {
            return; // One write at a time.
        }
        self.doing(s::DOING, &plain(&flow.name));
        let watch = Watch::new(self.start_progress(s::RUNNING_FLOW, cx));
        let (owner, given) = (asked.owner, asked.values.clone());
        self.run_write_with(
            window,
            cx,
            move |_| async move {
                match run::start(ground.place(), &asked, &plan, &watch).await {
                    Ok(end) => Ok(Some(end)),
                    Err(NotStarted::Changed(_)) => Ok(None),
                    Err(NotStarted::Plan(e)) => Err(said(&e)),
                    Err(e) => Err(sentence(&e.to_string())),
                }
            },
            move |this, end, window, cx| match end {
                Some(end) => this.flow_ended(end, window, cx),
                None => {
                    // Read afresh: the file itself may be what changed.
                    let read = match owner {
                        Owner::Mine => this.read_own_flows(),
                        Owner::Repository => this
                            .root()
                            .ok_or(FileError::NoFolder)
                            .and_then(|r| file::load_repo(&r)),
                    };
                    let now = read.ok().and_then(|l| l.find(&flow.name).cloned());
                    let again = (given, Some(s::FLOW_CHANGED.get()));
                    this.preview_flow(owner, now.unwrap_or(flow), again, window, cx);
                }
            },
        );
    }

    /// A finished flow is a line; one that stopped is every step with how it ended.
    fn flow_ended(&mut self, end: Ended, window: &mut Window, cx: &mut Context<Self>) {
        let name = plain(&end.plan.flow);
        if end.finished() {
            let done = s::flow_finished(&name, end.done);
            self.note_run(end.run, &end.plan, &done);
            self.op_notice = Some(done);
            self.refresh_github(true, cx);
            return;
        }
        let kind = self.repo.as_ref().map(|s| s.forge.kind).unwrap_or_default();
        let why = end.failed.map(|e| match e {
            StepError::Git(e) => error_text(&e),
            StepError::Forge(e) => super::github::gh_error(kind, e),
            StepError::Said(t) => sentence(&t),
        });
        let ask_words = Ask {
            title: s::FLOW_STOPPED.into(),
            ok: s::CLOSE.into(),
            main: Main::Primary,
        };
        #[cfg(test)]
        {
            self.flow_stopped = Some((end.done, why.clone()));
        }
        let (steps, done, conflicts) = (end.plan.steps, end.done, end.conflicts);
        let body = move |_: &mut Window, cx: &mut App| {
            let rows = steps.iter().enumerate().map(|(i, p)| {
                let mark = match (i.cmp(&done), &why) {
                    (std::cmp::Ordering::Less, _) => s::FlowMark::Done,
                    (std::cmp::Ordering::Equal, Some(why)) => s::FlowMark::Failed(why),
                    _ => s::FlowMark::NotRun,
                };
                step_row(i, p, Some(&mark), cx)
            });
            step_list("flow-ended")
                .children(rows.collect::<Vec<_>>())
                .when(conflicts, |d| d.child(s::FLOW_CONFLICTS))
                .into_any_element()
        };
        ask(window, cx, ask_words, body, None, |_, _| {});
    }
}

#[derive(Clone, Copy)]
enum RowAct {
    Edit,
    Share,
    Remove,
    Copy,
}

/// A flow in the list: its name, how many steps, what else can be done with it, and Run.
fn flow_row(weak: &WeakEntity<Tab>, owner: Owner, ix: usize, flow: &Flow) -> Div {
    let key = match owner {
        Owner::Mine => ix,
        Owner::Repository => 1000 + ix,
    };
    let acts: &'static [(s::Text, RowAct)] = match owner {
        Owner::Mine => &[
            (s::FLOW_EDIT, RowAct::Edit),
            (s::FLOW_SHARE, RowAct::Share),
            (s::FLOW_REMOVE, RowAct::Remove),
        ],
        Owner::Repository => &[(s::FLOW_COPY, RowAct::Copy)],
    };
    let (menu_tab, menu_flow) = (weak.clone(), flow.clone());
    let (run_tab, run_flow) = (weak.clone(), flow.clone());
    let about = format!(
        "{}  ·  {}",
        plain(&flow.name),
        s::flow_steps(flow.steps.len())
    );
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(clip(("flow-name", key), about).flex_1())
        .child(
            button::icon(("flow-more", key), icons::MORE, s::FLOW_MORE, false).dropdown_menu(
                crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                    acts.iter().fold(menu, |menu, (label, act)| {
                        let (tab, flow, act) = (menu_tab.clone(), menu_flow.clone(), *act);
                        menu.item(crate::ui::menus::item(*label).on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let flow = flow.clone();
                            let _ = tab.update(cx, |t, cx| t.flow_action(act, flow, w, cx));
                        }))
                    })
                }),
            ),
        )
        .child(
            button::primary(("flow-run", key), Size::Small)
                .label(s::FLOW_RUN)
                .on_click(move |_, w, cx| {
                    w.close_dialog(cx);
                    let flow = run_flow.clone();
                    let _ = run_tab.update(cx, |t, cx| {
                        t.preview_flow(owner, flow, Default::default(), w, cx);
                    });
                }),
        )
}
