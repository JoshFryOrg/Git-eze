//! The words of saved flows (`ui::tab::flows`, `ui::tab::flow_editor`).

use super::Text;
use crate::msg;

use crate::app::flows::file::{Problem, StepProblem};
use crate::app::flows::plan::Act;
use crate::app::flows::{Owner, Step};

pub const CMD_FLOWS: Text = Text::new("cmd-flows");
pub const FLOWS_TITLE: Text = Text::new("flows-title");
pub const FLOWS_MINE: Text = Text::new("flows-mine");
pub const FLOWS_REPO: Text = Text::new("flows-repo");
pub const FLOWS_NONE: Text = Text::new("flows-none");
pub const FLOW_NEW: Text = Text::new("flow-new");
pub const FLOW_RUN: Text = Text::new("flow-run");
pub const FLOW_MORE: Text = Text::new("flow-more");
pub const FLOW_EDIT: Text = Text::new("flow-edit");
pub const FLOW_SHARE: Text = Text::new("flow-share");
pub const FLOW_COPY: Text = Text::new("flow-copy");
pub const FLOW_REMOVE: Text = Text::new("flow-remove");
pub const FLOW_REMOVE_TITLE: Text = Text::new("flow-remove-title");
pub const FLOW_REMOVE_GO: Text = Text::new("flow-remove-go");
pub const FLOW_SHARE_TITLE: Text = Text::new("flow-share-title");
pub const FLOW_SHARE_GO: Text = Text::new("flow-share-go");
pub const FLOW_RUN_GO: Text = Text::new("flow-run-go");
pub const FLOW_READING: Text = Text::new("flow-reading");
pub const RUNNING_FLOW: Text = Text::new("running-flow");
pub const FLOW_STOPPED: Text = Text::new("flow-stopped");
pub const FLOW_CONFLICTS: Text = Text::new("flow-conflicts");
pub const FLOW_CHANGED: Text = Text::new("flow-changed");

pub const FLOW_EDIT_TITLE: Text = Text::new("flow-edit-title");
pub const FLOW_NAME: Text = Text::new("flow-name");
pub const FLOW_NAME_HINT: Text = Text::new("flow-name-hint");
pub const FLOW_ADD_STEP: Text = Text::new("flow-add-step");
pub const FLOW_UP: Text = Text::new("flow-up");
pub const FLOW_DOWN: Text = Text::new("flow-down");
pub const FLOW_DROP: Text = Text::new("flow-drop");
pub const FLOW_SAVE: Text = Text::new("flow-save");
pub const FLOW_ASKS: Text = Text::new("flow-asks");
pub const FLOW_BRANCH: Text = Text::new("flow-branch");
pub const FLOW_TAG: Text = Text::new("flow-tag");
pub const FLOW_MESSAGE: Text = Text::new("flow-message");
pub const FLOW_WORKFLOW: Text = Text::new("flow-workflow");
pub const FLOW_ON: Text = Text::new("flow-on");
pub const FLOW_INPUTS: Text = Text::new("flow-inputs");
pub const FLOW_PROGRAM: Text = Text::new("flow-program");
pub const FLOW_PROGRAM_HINT: Text = Text::new("flow-program-hint");
pub const FLOW_NO_SHELL: Text = Text::new("flow-no-shell");
pub const FLOW_BAD_INPUT: Text = Text::new("flow-bad-input");

/// Every kind of step, as "Add a step" lists them.
pub fn flow_kind(s: &Step) -> &'static str {
    match s {
        Step::Fetch => Text::new("flow-kind-fetch").get(),
        Step::Switch { .. } => Text::new("flow-kind-switch-branch").get(),
        Step::Pull => Text::new("flow-kind-pull").get(),
        Step::Merge { .. } => Text::new("flow-kind-merge-into-the").get(),
        Step::Push => Text::new("flow-kind-push").get(),
        Step::Tag { .. } => Text::new("flow-kind-create-tag").get(),
        Step::PushTag { .. } => Text::new("flow-kind-push-tag").get(),
        Step::StartRun { .. } => Text::new("flow-kind-start-a-ci").get(),
        Step::Command { .. } => Text::new("flow-kind-run-a-program").get(),
    }
}

pub fn flow_steps(n: usize) -> String {
    msg!("flow-steps", n)
}

/// One step of the preview, filled in; `on` is the branch checked out then.
pub fn flow_act(a: &Act, on: &str) -> String {
    match a {
        Act::Fetch => msg!("flow-act-fetch-from-every"),
        Act::Switch { branch, .. } => msg!("flow-act-switch-to", branch),
        Act::Pull { from, .. } => msg!("flow-act-pull-into", from, on),
        Act::Merge { branch, .. } => msg!("flow-act-merge-into", branch, on),
        Act::Push { to, .. } => msg!("flow-act-push-to", on, to),
        Act::Tag { name, .. } if on.is_empty() => msg!("flow-act-create-tag", name),
        Act::Tag { name, .. } => msg!("flow-act-create-tag-on", name, on),
        Act::PushTag { name, remote } => msg!("flow-act-push-tag-to", name, remote),
        Act::StartRun {
            repository,
            workflow,
            on,
            ..
        } => msg!("flow-act-start-in-on", workflow, repository, on),
        Act::Command { .. } => msg!("flow-act-run-a-program"),
    }
}

pub fn flow_run_title(name: &str) -> String {
    msg!("flow-run-title", name)
}

pub fn flow_finished(name: &str, n: usize) -> String {
    msg!("flow-finished", name, n)
}

pub fn flow_saved(name: &str) -> String {
    msg!("flow-saved", name)
}

/// A flow file that can't be used, and why.
pub fn flow_file_bad(owner: Owner, why: &str) -> String {
    match owner {
        Owner::Mine => msg!("flow-file-bad-your-saved-flows", why),
        Owner::Repository => msg!("flow-file-bad-this-repositorys-flows", why),
    }
}

/// How each step ended, for the list shown when a flow stops early.
pub enum FlowMark<'a> {
    Done,
    Failed(&'a str),
    NotRun,
}

pub fn flow_mark(m: &FlowMark) -> String {
    match m {
        FlowMark::Done => msg!("flow-mark-done"),
        FlowMark::Failed(why) => msg!("flow-mark-failed", why),
        FlowMark::NotRun => msg!("flow-mark-did-not-run"),
    }
}

pub fn flow_share_body(name: &str, file: &str, left_out: &[String], replaces: bool) -> String {
    let mut t = match replaces {
        true => msg!("flow-share-replaces", name, file),
        false => msg!("flow-share-adds", name, file),
    };
    if !left_out.is_empty() {
        t.push_str("\n\n");
        t.push_str(&msg!("flow-share-left-out"));
        for l in left_out {
            t.push_str(&format!("\n{l}"));
        }
    }
    t
}

pub fn flow_shared(file: &str) -> String {
    msg!("flow-shared", file)
}

/// Why the flow being edited can't be saved yet.
pub fn flow_problem(p: &Problem) -> String {
    match p {
        Problem::NoName => msg!("flow-problem-give-the-flow"),
        Problem::BadFlowName => msg!("flow-problem-use-a-shorter"),
        Problem::NoSteps => msg!("flow-problem-add-a-step"),
        Problem::TooManySteps => msg!("flow-problem-that-is-more"),
        Problem::Step { step, what } => match what {
            StepProblem::Missing(_) => msg!("flow-problem-fill-in-step", step),
            what => msg!("flow-problem-step", step, what = what.to_string()),
        },
    }
}

pub fn flow_taken(name: &str) -> String {
    msg!("flow-taken", name)
}
