//! The words of saved flows (`ui::tab::flows`, `ui::tab::flow_editor`).

use crate::app::flows::file::{Problem, StepProblem};
use crate::app::flows::plan::Act;
use crate::app::flows::{Owner, Step};

pub const CMD_FLOWS: &str = "Saved flows…";
pub const FLOWS_TITLE: &str = "Saved flows";
pub const FLOWS_MINE: &str = "Yours";
pub const FLOWS_REPO: &str = "In this repository";
pub const FLOWS_NONE: &str =
    "A flow is a list of steps run with one press, such as a release: merge, tag, push.";
pub const FLOW_NEW: &str = "New flow";
pub const FLOW_RUN: &str = "Run…";
pub const FLOW_MORE: &str = "More actions";
pub const FLOW_EDIT: &str = "Edit…";
pub const FLOW_SHARE: &str = "Share in this repository…";
pub const FLOW_COPY: &str = "Copy to yours";
pub const FLOW_REMOVE: &str = "Remove flow…";
pub const FLOW_REMOVE_TITLE: &str = "Remove this flow?";
pub const FLOW_REMOVE_GO: &str = "Remove";
pub const FLOW_SHARE_TITLE: &str = "Share this flow?";
pub const FLOW_SHARE_GO: &str = "Share";
pub const FLOW_RUN_GO: &str = "Run flow";
pub const FLOW_READING: &str = "Working out the steps…";
pub const RUNNING_FLOW: &str = "Running flow";
pub const FLOW_STOPPED: &str = "Flow stopped";
pub const FLOW_CONFLICTS: &str =
    "The files that clash are listed on the right. Resolve them, then run the flow again.";
pub const FLOW_CHANGED: &str = "The flow or the repository changed since you looked, so nothing was run. These are its steps now.";

pub const FLOW_EDIT_TITLE: &str = "Edit flow";
pub const FLOW_NAME: &str = "Name";
pub const FLOW_NAME_HINT: &str = "Release";
pub const FLOW_ADD_STEP: &str = "Add a step";
pub const FLOW_UP: &str = "Move up";
pub const FLOW_DOWN: &str = "Move down";
pub const FLOW_DROP: &str = "Remove step";
pub const FLOW_SAVE: &str = "Save";
pub const FLOW_ASKS: &str = "A word in braces, such as {version}, is asked for when the flow runs.";
pub const FLOW_BRANCH: &str = "Branch";
pub const FLOW_TAG: &str = "Tag, such as v{version}";
pub const FLOW_MESSAGE: &str = "Message (optional)";
pub const FLOW_WORKFLOW: &str = "Workflow";
pub const FLOW_ON: &str = "Branch or tag (the current one when empty)";
pub const FLOW_INPUTS: &str = "Values, one NAME=VALUE on each line (optional)";
pub const FLOW_PROGRAM: &str = "npm test";
pub const FLOW_PROGRAM_HINT: &str =
    "One program and what it is given. Pipes and && do not work here.";
pub const FLOW_NO_SHELL: &str = "Pipes, && and > do not work here. Add a step for each program.";
pub const FLOW_BAD_INPUT: &str = "Write each value as NAME=VALUE, one on each line.";

/// Every kind of step, as "Add a step" lists them.
pub fn flow_kind(s: &Step) -> &'static str {
    match s {
        Step::Fetch => "Fetch",
        Step::Switch { .. } => "Switch branch",
        Step::Pull => "Pull",
        Step::Merge { .. } => "Merge into the current branch",
        Step::Push => "Push",
        Step::Tag { .. } => "Create tag",
        Step::PushTag { .. } => "Push tag",
        Step::StartRun { .. } => "Start a CI run",
        Step::Command { .. } => "Run a program",
    }
}

pub fn flow_steps(n: usize) -> String {
    match n {
        1 => "1 step".into(),
        n => format!("{n} steps"),
    }
}

/// One step of the preview, filled in; `on` is the branch checked out then.
pub fn flow_act(a: &Act, on: &str) -> String {
    match a {
        Act::Fetch => "Fetch from every server".into(),
        Act::Switch { branch, .. } => format!("Switch to {branch}"),
        Act::Pull { from, .. } => format!("Pull {from} into {on}"),
        Act::Merge { branch, .. } => format!("Merge {branch} into {on}"),
        Act::Push { to, .. } => format!("Push {on} to {to}"),
        Act::Tag { name, .. } if on.is_empty() => format!("Create tag {name}"),
        Act::Tag { name, .. } => format!("Create tag {name} on {on}"),
        Act::PushTag { name, remote } => format!("Push tag {name} to {remote}"),
        Act::StartRun {
            repository,
            workflow,
            on,
            ..
        } => format!("Start {workflow} in {repository} on {on}"),
        Act::Command { .. } => "Run a program".into(),
    }
}

pub fn flow_run_title(name: &str) -> String {
    format!("Run {name}?")
}

pub fn flow_finished(name: &str, n: usize) -> String {
    format!("{name} finished: {}.", flow_steps(n))
}

pub fn flow_saved(name: &str) -> String {
    format!("Saved {name}.")
}

/// A flow file that can't be used, and why.
pub fn flow_file_bad(owner: Owner, why: &str) -> String {
    match owner {
        Owner::Mine => format!("Your saved flows can't be used: {why}."),
        Owner::Repository => format!("This repository's flows can't be used: {why}."),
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
        FlowMark::Done => "Done".into(),
        FlowMark::Failed(why) => format!("Failed: {why}"),
        FlowMark::NotRun => "Did not run".into(),
    }
}

pub fn flow_share_body(name: &str, file: &str, left_out: &[String], replaces: bool) -> String {
    let mut t = match replaces {
        true => format!("{name} in {file} is replaced by yours."),
        false => format!("{name} is added to {file}."),
    };
    t.push_str(" Commit that file to share it.");
    if !left_out.is_empty() {
        t.push_str("\n\nLeft out, because a repository's flow holds git steps only:");
        for l in left_out {
            t.push_str(&format!("\n{l}"));
        }
    }
    t
}

pub fn flow_shared(file: &str) -> String {
    format!("Written to {file}. Commit it to share the flow.")
}

/// Why the flow being edited can't be saved yet.
pub fn flow_problem(p: &Problem) -> String {
    match p {
        Problem::NoName => "Give the flow a name.".into(),
        Problem::BadFlowName => "Use a shorter name, with no hidden characters.".into(),
        Problem::NoSteps => "Add a step.".into(),
        Problem::TooManySteps => "That is more steps than a flow can hold.".into(),
        Problem::Step { step, what } => match what {
            StepProblem::Missing(_) => format!("Fill in step {step}."),
            what => format!("Step {step}: {what}."),
        },
    }
}

pub fn flow_taken(name: &str) -> String {
    format!("You already have a flow called {name}.")
}
