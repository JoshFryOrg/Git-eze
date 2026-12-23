//! The words of starting a CI run by hand (`ui::tab::start_run`).

use crate::forge::dispatch::FillError;

pub const CMD_START_RUN: &str = "Start a CI run…";
pub const RUN_TITLE: &str = "Start a CI run";
pub const RUN_ON: &str = "Branch or tag";
pub const RUN_WORKFLOW: &str = "Workflow";
pub const RUN_READING: &str = "Reading what can be started…";
pub const RUN_NONE: &str = "Nothing can be started by hand here. It needs a workflow that allows it, on a branch or tag that has been pushed.";
pub const RUN_NEXT: &str = "Next";
pub const RUN_CONFIRM: &str = "Start this run?";
pub const RUN_START: &str = "Start run";
pub const RUN_OPEN: &str = "Open the run";
pub const RUN_UNSUPPORTED: &str = "This repository's server can't start CI runs from the app.";
pub const RUN_PIPELINE: &str = "Pipeline";
pub const RUN_LIST_HINT: &str = "A list, such as [\"a\", \"b\"]";
pub const TOK_REFUSED_RUN: &str = "Starting a CI run";
pub const TOK_FEATURE_RUNS: &str = "Start CI runs, run them again or stop them";

pub fn run_needed(name: &str) -> String {
    format!("{name} (needed)")
}

/// The repository, the workflow and where it runs, then each value.
pub fn run_confirm(repo: &str, workflow: &str, on: &str, values: &[(String, String)]) -> String {
    let mut t = format!("Repository: {repo}\nWorkflow: {workflow}\nBranch or tag: {on}");
    if !values.is_empty() {
        t.push('\n');
    }
    for (name, value) in values {
        t.push_str(&format!("\n{name}: {value}"));
    }
    t
}

pub fn run_started(workflow: &str, on: &str) -> String {
    format!("Started {workflow} on {on}.")
}

pub fn run_problem(e: &FillError) -> String {
    match e {
        FillError::Missing(n) => format!("Fill in {n}."),
        FillError::NotAnOption { name, .. } => format!("Choose one of the values for {name}."),
        FillError::NotYesNo(n) => format!("{n} is yes or no."),
        FillError::NotANumber(n) => format!("{n} must be a number."),
        FillError::NotAList(n) => format!("{n} must be a list, such as [\"a\", \"b\"]."),
        FillError::Unknown(n) => format!("This workflow doesn't ask for {n}."),
    }
}
