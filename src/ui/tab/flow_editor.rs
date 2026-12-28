//! The editor for a person's own flow: its name and its steps, one row each. What can't be saved
//! says why on the Save button; the checks are `app::flows::file::check_flow`'s.

use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};

use super::*;
use crate::app::flows::file;
use crate::app::flows::{Flow, Owner, Step};
use crate::git::ops::{command_words, join_words};
use crate::ui::button::{self, Size};
use crate::ui::modal::{Ask, Main, ask_checked};
use crate::ui::zoom::px;

/// One step being edited: its kind (its own values unused) and a field for each of its values.
struct Row {
    kind: Step,
    fields: Vec<Entity<InputState>>,
    /// A CI run's values.
    lines: Option<Entity<TextareaState>>,
}

pub(super) struct FlowEditor {
    name: Entity<InputState>,
    rows: Vec<Row>,
}

/// The kinds "Add a step" offers, in the order a release uses them.
fn kinds() -> Vec<Step> {
    let text = String::new;
    vec![
        Step::Fetch,
        Step::Switch { branch: text() },
        Step::Pull,
        Step::Merge { branch: text() },
        Step::Push,
        Step::Tag {
            name: text(),
            message: text(),
        },
        Step::PushTag { name: text() },
        Step::StartRun {
            workflow: text(),
            on: text(),
            inputs: Vec::new(),
        },
        Step::Command { run: Vec::new() },
    ]
}

/// What a new flow starts from: the commonest release there is.
fn starter() -> Flow {
    let tag = || "v{version}".to_string();
    Flow {
        name: String::new(),
        steps: vec![
            Step::Fetch,
            Step::Pull,
            Step::Tag {
                name: tag(),
                message: String::new(),
            },
            Step::PushTag { name: tag() },
        ],
    }
}

/// A step's fields: what each is called, and what it holds.
fn fields_of(step: &Step) -> Vec<(&'static str, String)> {
    match step {
        Step::Fetch | Step::Pull | Step::Push => Vec::new(),
        Step::Switch { branch } | Step::Merge { branch } => {
            vec![(s::FLOW_BRANCH.get(), branch.clone())]
        }
        Step::Tag { name, message } => vec![
            (s::FLOW_TAG.get(), name.clone()),
            (s::FLOW_MESSAGE.get(), message.clone()),
        ],
        Step::PushTag { name } => vec![(s::FLOW_TAG.get(), name.clone())],
        Step::StartRun { workflow, on, .. } => {
            vec![
                (s::FLOW_WORKFLOW.get(), workflow.clone()),
                (s::FLOW_ON.get(), on.clone()),
            ]
        }
        Step::Command { run } => vec![(s::FLOW_PROGRAM.get(), join_words(run))],
    }
}

/// A step in words, for "left out" when a flow is shared.
pub(super) fn step_words(step: &Step) -> String {
    let what: Vec<String> = fields_of(step).into_iter().map(|(_, v)| v).collect();
    format!("{}: {}", s::flow_kind(step), what.join(" ").trim())
}

impl Row {
    fn new(kind: Step, window: &mut Window, cx: &mut Context<FlowEditor>) -> Self {
        let field = |(hint, value): (&'static str, String)| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(hint)
                    .default_value(value)
            })
        };
        let fields = fields_of(&kind).into_iter().map(field).collect();
        let lines = match &kind {
            Step::StartRun { inputs, .. } => {
                let text: Vec<_> = inputs.iter().map(|(k, v)| format!("{k}={v}")).collect();
                Some(cx.new(|cx| {
                    TextareaState::new(window, cx)
                        .auto_grow(2, 6)
                        .placeholder(s::FLOW_INPUTS)
                        .default_value(text.join("\n"))
                }))
            }
            _ => None,
        };
        Self {
            kind,
            fields,
            lines,
        }
    }

    fn step(&self, cx: &App) -> Result<Step, String> {
        let value = |i: usize| self.fields[i].read(cx).value().trim().to_string();
        Ok(match &self.kind {
            Step::Fetch => Step::Fetch,
            Step::Pull => Step::Pull,
            Step::Push => Step::Push,
            Step::Switch { .. } => Step::Switch { branch: value(0) },
            Step::Merge { .. } => Step::Merge { branch: value(0) },
            Step::Tag { .. } => Step::Tag {
                name: value(0),
                message: value(1),
            },
            Step::PushTag { .. } => Step::PushTag { name: value(0) },
            Step::StartRun { .. } => {
                let text = self.lines.as_ref().map(|l| l.read(cx).value().to_string());
                Step::StartRun {
                    workflow: value(0),
                    on: value(1),
                    inputs: pairs(&text.unwrap_or_default())?,
                }
            }
            Step::Command { .. } => {
                let run = command_words(&value(0)).unwrap_or_default();
                // Nothing here reads these, so the program would be handed them as words.
                let shell = ["&&", "||", "|", ";", "&", ">", ">>", "<", "2>&1"];
                if run.iter().any(|w| shell.contains(&w.as_str())) {
                    return Err(s::FLOW_NO_SHELL.into());
                }
                Step::Command { run }
            }
        })
    }
}

/// `NAME=VALUE` lines as pairs.
fn pairs(text: &str) -> Result<Vec<(String, String)>, String> {
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let one = |l: &str| match l.split_once('=') {
        Some((k, v)) if !k.trim().is_empty() => Ok((k.trim().into(), v.trim().into())),
        _ => Err(s::FLOW_BAD_INPUT.to_string()),
    };
    lines.map(one).collect()
}

impl FlowEditor {
    fn new(flow: Flow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(s::FLOW_NAME_HINT)
                .default_value(flow.name)
        });
        let steps = flow.steps.into_iter();
        let rows = steps.map(|s| Row::new(s, window, cx)).collect();
        Self { name, rows }
    }

    /// The flow as written, or why it can't be saved. `others` are the names already taken.
    fn flow(&self, others: &[String], cx: &App) -> Result<Flow, String> {
        let steps = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| r.step(cx).map_err(|e| format!("{}. {e}", i + 1)));
        let flow = Flow {
            name: self.name.read(cx).value().trim().to_string(),
            steps: steps.collect::<Result<_, _>>()?,
        };
        file::check_flow(&flow, Owner::Mine).map_err(|e| s::flow_problem(&e))?;
        match others.iter().any(|o| file::same(o, &flow.name)) {
            true => Err(s::flow_taken(&flow.name)),
            false => Ok(flow),
        }
    }

    fn add(&mut self, kind: Step, window: &mut Window, cx: &mut Context<Self>) {
        let row = Row::new(kind, window, cx);
        if let Some(f) = row.fields.first() {
            window.focus(&f.read(cx).focus_handle(cx), cx);
        }
        self.rows.push(row);
        cx.notify();
    }

    fn row(&self, ix: usize, row: &Row, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let last = self.rows.len() - 1;
        use gpui_kit::component::Disableable as _;
        let move_to = |to: usize| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                this.rows.swap(ix, to);
                cx.notify();
            })
        };
        let up = move_to(ix.saturating_sub(1));
        let down = move_to((ix + 1).min(last));
        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .border_1()
            .border_color(theme.border)
            .radius_row()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .child(format!("{}. {}", ix + 1, s::flow_kind(&row.kind))),
                    )
                    .child(
                        button::icon(("flow-up", ix), icons::STEP_UP, s::FLOW_UP, false)
                            .disabled(ix == 0)
                            .on_click(up),
                    )
                    .child(
                        button::icon(("flow-down", ix), icons::STEP_DOWN, s::FLOW_DOWN, false)
                            .disabled(ix == last)
                            .on_click(down),
                    )
                    .child(
                        button::icon(("flow-drop", ix), icons::DELETE, s::FLOW_DROP, false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.rows.remove(ix);
                                cx.notify();
                            })),
                    ),
            )
            .children(row.fields.iter().map(Input::new))
            .children(row.lines.as_ref().map(Textarea::new))
            .when(matches!(row.kind, Step::Command { .. }), |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(s::FLOW_PROGRAM_HINT),
                )
            })
    }

    #[cfg(test)]
    pub(super) fn write(
        &mut self,
        name: &str,
        step: Step,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = name.to_string();
        self.name.update(cx, |n, cx| n.set_value(name, window, cx));
        self.add(step, window, cx);
    }
}

impl Render for FlowEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<Div> = (self.rows.iter().enumerate())
            .map(|(i, r)| self.row(i, r, cx))
            .collect();
        let me = cx.entity().downgrade();
        let add = button::secondary("flow-add", Size::Small)
            .label(s::FLOW_ADD_STEP)
            .dropdown_menu(crate::ui::menus::full(move |menu: PopupMenu, _, _| {
                kinds().into_iter().fold(menu, |menu, kind| {
                    let me = me.clone();
                    let label = s::flow_kind(&kind);
                    menu.item(crate::ui::menus::item(label).on_click(move |_, w, cx| {
                        let kind = kind.clone();
                        let _ = me.update(cx, |e, cx| e.add(kind, w, cx));
                    }))
                })
            }));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .text_sm()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_xs().child(s::FLOW_NAME))
                    .child(Input::new(&self.name)),
            )
            .child(
                div()
                    .id("flow-rows")
                    .flex()
                    .flex_col()
                    .gap_2()
                    .max_h(px(380.))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(div().flex().child(add))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(s::FLOW_ASKS),
            )
    }
}

impl Tab {
    /// Edits the person's own flow called `name`, or a new one.
    pub(super) fn edit_flow(
        &mut self,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let read = match self.read_own_flows() {
            Ok(r) => r,
            Err(e) => return self.say_error(s::flow_file_bad(Owner::Mine, &e.to_string()), cx),
        };
        let old = name.as_ref().and_then(|n| read.find(n).cloned());
        let old_name = old.as_ref().map(|f| f.name.clone());
        let others: Vec<String> = read.flows.iter().map(|f| f.name.clone()).collect();
        let others: Vec<String> = others
            .into_iter()
            .filter(|n| Some(n) != old_name.as_ref())
            .collect();
        let title = match old {
            Some(_) => s::FLOW_EDIT_TITLE,
            None => s::FLOW_NEW,
        };
        let flow = old.unwrap_or_else(starter);
        let editor = cx.new(|cx| FlowEditor::new(flow, window, cx));
        #[cfg(test)]
        {
            self.flow_editor = Some(editor.clone());
        }
        let focus = editor.read(cx).name.read(cx).focus_handle(cx);
        let (shown, checked, taken) = (editor.clone(), editor.clone(), others.clone());
        let weak = cx.entity().downgrade();
        ask_checked(
            window,
            cx,
            Ask {
                title: title.into(),
                ok: s::FLOW_SAVE.into(),
                main: Main::Primary,
            },
            move |_, _| shown.clone().into_any_element(),
            Some(focus),
            move |cx| checked.read(cx).flow(&taken, cx).err().map(Into::into),
            move |window, cx| {
                let Ok(flow) = editor.read(cx).flow(&others, cx) else {
                    return;
                };
                let old = old_name.clone();
                let _ = weak.update(cx, |t, cx| {
                    t.change_own(window, cx, |all| {
                        match all.iter_mut().find(|f| Some(&f.name) == old.as_ref()) {
                            Some(f) => *f = flow,
                            None => all.push(flow),
                        }
                    });
                });
            },
        );
    }
}
