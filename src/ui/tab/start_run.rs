//! "Start a CI run": pick what to start and the branch or tag, fill in what it asks for, then one
//! confirmation. The provider's side is `forge::dispatch`; the ACTIONS section, the command
//! palette and a branch's or tag's menu open it.

use std::sync::Arc;

use gpui_kit::component::IndexPath;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};

use super::*;
use crate::app::unusual::plain;
use crate::forge::dispatch::{self, Filled, InputKind, NewRun, StartedRun, Workflow};
use crate::forge::{CheckState, Forge};
use crate::git::refs::Ref;
use crate::ui::modal::{Ask, Main};
use crate::ui::zoom::px;

type Picker = Entity<SelectState<SearchableVec<String>>>;

/// How a value is typed or picked.
enum Entry {
    Text(Entity<InputState>),
    Choice(Picker),
    YesNo(bool),
}

/// What the dialog holds while it is open.
pub(super) struct RunForm {
    forge: Arc<dyn Forge>,
    /// The branch or tag, and the picker that changes it.
    on: String,
    on_picker: Picker,
    /// What can be started there; `None` while it is read.
    found: Option<Result<Vec<Workflow>, String>>,
    which: usize,
    which_picker: Option<Picker>,
    entries: Vec<Entry>,
    _subs: Vec<Subscription>,
}

fn picker(
    items: Vec<String>,
    at: Option<usize>,
    window: &mut Window,
    cx: &mut Context<RunForm>,
) -> Picker {
    cx.new(|cx| {
        SelectState::new(
            SearchableVec::new(items),
            at.map(IndexPath::new),
            window,
            cx,
        )
        .searchable(true)
    })
}

/// A workflow's name as shown; GitLab's pipeline has none of its own.
fn shown_name(w: &Workflow) -> String {
    match w.name.is_empty() {
        true => s::RUN_PIPELINE.into(),
        false => plain(&w.name),
    }
}

impl RunForm {
    fn new(
        forge: Arc<dyn Forge>,
        places: Vec<String>,
        on: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let at = places.iter().position(|p| *p == on);
        let on_picker = picker(places, at, window, cx);
        let sub = cx.subscribe_in(
            &on_picker,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<String>>, window, cx| {
                if let SelectEvent::Confirm(Some(on)) = ev {
                    this.on = on.clone();
                    this.read(window, cx);
                }
            },
        );
        let mut form = Self {
            forge,
            on,
            on_picker,
            found: None,
            which: 0,
            which_picker: None,
            entries: Vec::new(),
            _subs: vec![sub],
        };
        form.read(window, cx);
        form
    }

    /// Reads what can be started on the chosen branch or tag.
    fn read(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.found = None;
        self.which_picker = None;
        self.entries.clear();
        let (forge, on) = (self.forge.clone(), self.on.clone());
        cx.spawn_in(window, async move |this, cx| {
            let found = forge.workflows(&on).await;
            let found = found.map_err(|e| super::github::gh_error(forge.kind(), e));
            let _ = this.update_in(cx, |this, window, cx| {
                // Another one was picked meanwhile.
                if this.on == on {
                    this.take(found, window, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn take(
        &mut self,
        found: Result<Vec<Workflow>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let names: Vec<String> = found.iter().flatten().map(shown_name).collect();
        self.found = Some(found);
        if names.len() > 1 {
            let p = picker(names, Some(0), window, cx);
            self._subs.truncate(1);
            self._subs.push(cx.subscribe_in(
                &p,
                window,
                |this, p, ev: &SelectEvent<SearchableVec<String>>, window, cx| {
                    if matches!(ev, SelectEvent::Confirm(Some(_))) {
                        // By place, not by name: two workflows may share one.
                        let at = p.read(cx).selected_index(cx).map_or(0, |i| i.row);
                        this.show(at, window, cx);
                    }
                },
            ));
            self.which_picker = Some(p);
        }
        self.show(0, window, cx);
    }

    fn workflow(&self) -> Option<&Workflow> {
        self.found.as_ref()?.as_ref().ok()?.get(self.which)
    }

    /// Shows what the workflow at `which` asks for, each at its default.
    fn show(&mut self, which: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.which = which;
        let inputs = self.workflow().map(|w| w.inputs.clone());
        let entry = |i: &dispatch::RunInput, window: &mut Window, cx: &mut Context<Self>| {
            let start = i.start_value();
            match i.kind {
                InputKind::YesNo => Entry::YesNo(start == "true"),
                InputKind::Choice => {
                    let at = i.options.iter().position(|o| *o == start);
                    Entry::Choice(picker(i.options.clone(), at, window, cx))
                }
                _ => Entry::Text(cx.new(|cx| {
                    let hint = match i.kind {
                        InputKind::List => s::RUN_LIST_HINT.get(),
                        _ => "",
                    };
                    InputState::new(window, cx)
                        .placeholder(hint)
                        .default_value(start)
                })),
            }
        };
        self.entries = inputs
            .unwrap_or_default()
            .iter()
            .map(|i| entry(i, window, cx))
            .collect();
        cx.notify();
    }

    /// The run as filled in, or why it can't be started yet.
    fn run(&self, cx: &App) -> Result<NewRun, String> {
        let w = match &self.found {
            None => return Err(s::RUN_READING.into()),
            Some(Err(e)) => return Err(e.clone()),
            Some(Ok(all)) => all.get(self.which).ok_or(s::RUN_NONE)?,
        };
        let given: Vec<(String, String)> = w
            .inputs
            .iter()
            .zip(&self.entries)
            .map(|(i, e)| {
                let value = match e {
                    Entry::Text(t) => t.read(cx).value().to_string(),
                    Entry::Choice(c) => c.read(cx).selected_value().cloned().unwrap_or_default(),
                    Entry::YesNo(yes) => yes.to_string(),
                };
                (i.name.clone(), value)
            })
            .collect();
        Ok(NewRun {
            values: dispatch::fill(w, &given).map_err(|e| plain(&s::run_problem(&e)))?,
            workflow: w.clone(),
            on: self.on.clone(),
        })
    }

    #[cfg(test)]
    pub(super) fn type_in(
        &mut self,
        ix: usize,
        text: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Entry::Text(t)) = self.entries.get(ix) {
            t.update(cx, |t, cx| t.set_value(text, window, cx));
        }
    }

    fn entry_row(&self, ix: usize, cx: &mut Context<Self>) -> Option<Div> {
        let i = self.workflow()?.inputs.get(ix)?;
        let name = plain(&i.name);
        let muted = cx.theme().muted_foreground;
        let label = match i.required {
            true => s::run_needed(&name),
            false => name.clone(),
        };
        let about = plain(&i.description);
        let field = match self.entries.get(ix)? {
            Entry::YesNo(yes) => Checkbox::new(("run-yes", ix))
                .label(label.clone())
                .checked(*yes)
                .on_click(cx.listener(move |this, yes: &bool, _, cx| {
                    this.entries[ix] = Entry::YesNo(*yes);
                    cx.notify();
                }))
                .into_any_element(),
            Entry::Text(t) => Input::new(t).into_any_element(),
            Entry::Choice(c) => Select::new(c).into_any_element(),
        };
        let named = matches!(self.entries.get(ix)?, Entry::YesNo(_));
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .when(!named, |d| d.child(div().text_xs().child(label)))
                .child(field)
                .when(!about.is_empty(), |d| {
                    d.child(div().text_xs().text_color(muted).child(about))
                }),
        )
    }
}

fn labelled(label: &'static str, field: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_xs().child(label))
        .child(field)
}

impl Render for RunForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<Div> = (0..self.entries.len())
            .filter_map(|ix| self.entry_row(ix, cx))
            .collect();
        div()
            .id("run-form")
            .flex()
            .flex_col()
            .gap_3()
            .max_h(px(460.))
            .overflow_y_scroll()
            .text_sm()
            .child(labelled(s::RUN_ON.get(), Select::new(&self.on_picker)))
            .when(self.found.is_none(), |d| {
                d.child(crate::ui::pattern::loading(s::RUN_READING, cx))
            })
            .when_some(self.which_picker.as_ref(), |d, p| {
                d.child(labelled(s::RUN_WORKFLOW.get(), Select::new(p)))
            })
            .when(self.which_picker.is_none(), |d| {
                // One is not a choice: its name says what will be started.
                d.children(
                    self.workflow()
                        .map(|w| labelled(s::RUN_WORKFLOW.get(), shown_name(w))),
                )
            })
            .children(rows)
    }
}

impl Tab {
    /// Where the server knows the checked-out branch: its upstream's name, else its own.
    fn current_place(&self) -> Option<String> {
        let st = self.repo.as_ref()?;
        let head = st.refs_of(RefKind::Branch).find(|r| r.is_head)?;
        Some(server_name(head, &st.remotes))
    }

    /// The branches of the default remote, then the tags; `on` first when it is neither.
    fn run_places(&self, on: &str) -> Vec<String> {
        let Some(st) = self.repo.as_ref() else {
            return Vec::new();
        };
        let origin = st.default_remote();
        let mut all: Vec<String> = st
            .refs_of(RefKind::Remote)
            .filter_map(|r| crate::git::refs::split_remote(&r.name, &st.remotes))
            .filter(|(r, b)| origin.as_deref() == Some(*r) && *b != "HEAD")
            .map(|(_, b)| b.to_string())
            .collect();
        for t in st.refs_of(RefKind::Tag) {
            if !all.contains(&t.name) {
                all.push(t.name.clone());
            }
        }
        if !on.is_empty() && !all.iter().any(|p| p == on) {
            all.insert(0, on.to_string());
        }
        all
    }

    /// Opens the dialog for `on` (a branch or tag as the server names it), else the checked-out
    /// branch.
    pub(super) fn open_start_run(
        &mut self,
        on: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.repo.is_none() {
            return;
        }
        let able = self.forge_capabilities().start_runs;
        let Some(forge) = self.gh(cx).filter(|_| able) else {
            self.op_error = Some(s::RUN_UNSUPPORTED.into());
            cx.notify();
            return;
        };
        if self.needs_sign_in(cx) {
            self.open_sign_in(None, window, cx);
            return;
        }
        let on = on.or_else(|| self.current_place());
        let on = on.or_else(|| self.repo.as_ref()?.github.default_branch.clone());
        let on = on.unwrap_or_default();
        let places = self.run_places(&on);
        let form = cx.new(|cx| RunForm::new(forge, places, on, window, cx));
        let focus = form.read(cx).on_picker.read(cx).focus_handle(cx);
        let (shown, checked) = (form.clone(), form.clone());
        #[cfg(test)]
        {
            self.run_form = Some(form.clone());
        }
        let weak = cx.entity().downgrade();
        crate::ui::modal::ask_checked(
            window,
            cx,
            Ask {
                title: s::RUN_TITLE.into(),
                ok: s::RUN_NEXT.into(),
                main: Main::Primary,
            },
            move |_, _| shown.clone().into_any_element(),
            Some(focus),
            move |cx| checked.read(cx).run(cx).err().map(Into::into),
            move |window, cx| {
                if let Ok(new) = form.read(cx).run(cx) {
                    let _ = weak.update(cx, |t, cx| t.confirm_run(new, window, cx));
                }
            },
        );
    }

    /// The one confirmation: the repository, the workflow, where it runs and every value.
    fn confirm_run(&mut self, new: NewRun, window: &mut Window, cx: &mut Context<Self>) {
        let Some(st) = self.repo.as_ref() else {
            return;
        };
        let one = |v: &Filled| (plain(&v.name), plain(&v.value));
        let values: Vec<_> = new.values.iter().map(one).collect();
        let body = s::run_confirm(
            &st.forge.repo,
            &shown_name(&new.workflow),
            &plain(&new.on),
            &values,
        );
        self.confirm_as(
            window,
            cx,
            ButtonVariant::Primary,
            (s::RUN_CONFIRM.get(), s::RUN_START.get()),
            body,
            move |this, window, cx| this.start_run(new.clone(), window, cx),
        );
    }

    fn start_run(&mut self, new: NewRun, window: &mut Window, cx: &mut Context<Self>) {
        let Some(forge) = self.gh(cx) else {
            return;
        };
        let (name, on) = (shown_name(&new.workflow), plain(&new.on));
        self.doing(s::STARTING_RUN, &name);
        self.run_write_with(
            window,
            cx,
            move |_| async move {
                let started = forge.start_run(&new).await;
                started.map_err(|e| super::github::gh_error(forge.kind(), e))
            },
            move |this, run, _, cx| {
                let said = s::run_started(&name, &on);
                this.op_notice = Some(said.clone());
                this.started_run = started_run(run, name, on).map(|r| (said, r));
                this.refresh_github(true, cx);
            },
        );
    }

    /// Keeps the CI run a flow started, for the "Open the run" button of the notice `said`.
    pub(super) fn note_run(
        &mut self,
        run: Option<StartedRun>,
        plan: &crate::app::flows::plan::Plan,
        said: &str,
    ) {
        use crate::app::flows::plan::Act;
        let last = plan.steps.iter().rev().find_map(|p| match &p.act {
            Act::StartRun { workflow, on, .. } => Some((plain(workflow), plain(on))),
            _ => None,
        });
        self.started_run = run
            .zip(last)
            .and_then(|(run, (name, on))| started_run(run, name, on))
            .map(|r| (said.to_string(), r));
    }

    /// The run the notice on screen is about, for its "Open the run" button.
    pub(super) fn run_of_notice(&self) -> Option<crate::forge::CheckRun> {
        let (said, run) = self.started_run.as_ref()?;
        (self.op_notice.as_ref() == Some(said)).then(|| run.clone())
    }
}

/// The started run as the log pane opens it; `None` when the server did not say which it is.
fn started_run(run: StartedRun, name: String, on: String) -> Option<crate::forge::CheckRun> {
    Some(crate::forge::CheckRun {
        id: run.id?,
        title: name.clone(),
        pipeline: name,
        state: CheckState::Pending,
        branch: on,
        url: run.url,
        ..Default::default()
    })
}

/// What the server calls a branch or tag.
fn server_name(r: &Ref, remotes: &[String]) -> String {
    use crate::git::refs::{on_server, split_remote};
    match r.kind {
        RefKind::Remote => split_remote(&r.name, remotes)
            .map_or(&*r.name, |(_, b)| b)
            .into(),
        _ => on_server(&r.name, r.upstream.as_deref().filter(|_| !r.gone), remotes),
    }
}

/// "Start a CI run…" at the end of a branch's or tag's menu, where the provider can.
pub(super) fn with_start_run(
    menu: PopupMenu,
    weak: &WeakEntity<Tab>,
    r: &Ref,
    cx: &App,
) -> PopupMenu {
    let on: Option<String> = weak.upgrade().and_then(|t| {
        let t = t.read(cx);
        let able = t.forge_capabilities().start_runs && r.kind != RefKind::Stash;
        let st = t.repo.as_ref().filter(|_| able)?;
        Some(server_name(r, &st.remotes))
    });
    let Some(on) = on else {
        return menu;
    };
    let weak = weak.clone();
    menu.separator()
        .item(
            crate::ui::menus::item(s::CMD_START_RUN).on_click(move |_, window, cx| {
                let on = Some(on.clone());
                let _ = weak.update(cx, |t, cx| t.open_start_run(on, window, cx));
            }),
        )
}
