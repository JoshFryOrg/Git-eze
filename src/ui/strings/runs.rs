//! The words of starting a CI run by hand (`ui::tab::start_run`).

use super::Text;
use crate::msg;

use crate::forge::dispatch::FillError;

pub const CMD_START_RUN: Text = Text::new("cmd-start-run");
pub const RUN_TITLE: Text = Text::new("run-title");
pub const RUN_ON: Text = Text::new("run-on");
pub const RUN_WORKFLOW: Text = Text::new("run-workflow");
pub const RUN_READING: Text = Text::new("run-reading");
pub const RUN_NONE: Text = Text::new("run-none");
pub const RUN_NEXT: Text = Text::new("run-next");
pub const RUN_CONFIRM: Text = Text::new("run-confirm");
pub const RUN_START: Text = Text::new("run-start");
pub const RUN_OPEN: Text = Text::new("run-open");
pub const RUN_UNSUPPORTED: Text = Text::new("run-unsupported");
pub const RUN_PIPELINE: Text = Text::new("run-pipeline");
pub const RUN_LIST_HINT: Text = Text::new("run-list-hint");
pub const TOK_REFUSED_RUN: Text = Text::new("tok-refused-run");
pub const TOK_FEATURE_RUNS: Text = Text::new("tok-feature-runs");

pub fn run_needed(name: &str) -> String {
    msg!("run-needed", name)
}

/// The repository, the workflow and where it runs, then each value.
pub fn run_confirm(repo: &str, workflow: &str, on: &str, values: &[(String, String)]) -> String {
    let mut t = msg!("run-confirm-said", repo, workflow, on);
    if !values.is_empty() {
        t.push('\n');
    }
    for (name, value) in values {
        t.push_str(&format!("\n{name}: {value}"));
    }
    t
}

pub fn run_started(workflow: &str, on: &str) -> String {
    msg!("run-started", workflow, on)
}

pub fn run_problem(e: &FillError) -> String {
    match e {
        FillError::Missing(n) => msg!("run-problem-fill-in", n),
        FillError::NotAnOption { name, .. } => msg!("run-problem-choose-one-of", name),
        FillError::NotYesNo(n) => msg!("run-problem-is-yes-or", n),
        FillError::NotANumber(n) => msg!("run-problem-must-be-a", n),
        FillError::NotAList(n) => msg!("run-problem-must-be-a-x", n),
        FillError::Unknown(n) => msg!("run-problem-this-workflow-doesnt", n),
    }
}
