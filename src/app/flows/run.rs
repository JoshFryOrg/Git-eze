//! Runs a confirmed [`Plan`], a step at a time, through the functions the app's own buttons call.
//! It stops at the first step that fails or when asked to, never forces a push, and never runs a
//! step whose branch is not the one that was confirmed.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::plan::{Act, Asked, Place, Plan, PlanError, Planned};
use crate::forge::Forge;
use crate::forge::dispatch::{self, NewRun, StartedRun};
use crate::git::branch_ops::is_diverged_error;
use crate::git::repo::Repo;
use crate::git::runner::{Progress, Runner};
use crate::git::switch::{Changes, Switched, To};
use crate::git::{GitError, Mode};

/// Follows a running flow and can stop it.
#[derive(Clone, Default)]
pub struct Watch {
    /// The running step's own progress; cancelling it stops the flow.
    pub progress: Progress,
    at: Arc<AtomicUsize>,
}

impl Watch {
    pub fn new(progress: Progress) -> Self {
        let at = Arc::default();
        Self { progress, at }
    }

    /// The step running now, counted from 0.
    pub fn at(&self) -> usize {
        self.at.load(Ordering::Relaxed)
    }
}

/// Why nothing was run at all.
#[derive(Debug, thiserror::Error)]
pub enum NotStarted {
    #[error("{0}")]
    Plan(#[from] PlanError),
    /// Holds what it would do now, to be looked at and confirmed again.
    #[error("The flow or the repository changed since you looked, so nothing was run")]
    Changed(Box<Plan>),
    #[error("Finish or stop what git is in the middle of first, so nothing was run")]
    Busy,
}

/// Why a step failed, in the words of what failed.
#[derive(Debug, thiserror::Error)]
pub enum StepError {
    #[error("{0}")]
    Git(GitError),
    /// What the server's own program said, starting a CI run.
    #[error("{0}")]
    Forge(GitError),
    #[error("{0}")]
    Said(String),
}

impl From<GitError> for StepError {
    fn from(e: GitError) -> Self {
        StepError::Git(e)
    }
}

/// How a flow ended. Steps before `done` ran; the one at `done` is the one that failed, if any;
/// those after it did not run.
#[derive(Debug)]
pub struct Ended {
    pub plan: Plan,
    pub done: usize,
    pub failed: Option<StepError>,
    /// It was stopped by the person, not by a failure.
    pub stopped: bool,
    /// The failed step left conflicts to resolve.
    pub conflicts: bool,
    /// The last CI run it started.
    pub run: Option<StartedRun>,
}

impl Ended {
    pub fn finished(&self) -> bool {
        self.done == self.plan.steps.len()
    }
}

/// Plans `asked` afresh and runs it only when that is still exactly `confirmed`.
pub async fn start(
    place: Place<'_>,
    asked: &Asked,
    confirmed: &Plan,
    watch: &Watch,
) -> Result<Ended, NotStarted> {
    let now = place.plan(asked).await?;
    if now != *confirmed {
        return Err(NotStarted::Changed(Box::new(now)));
    }
    let paused = place.repo.in_progress().await.map_err(PlanError::Git)?;
    if paused.is_some() {
        return Err(NotStarted::Busy);
    }
    let mut end = Ended {
        plan: now,
        done: 0,
        failed: None,
        stopped: false,
        conflicts: false,
        run: None,
    };
    for i in 0..end.plan.steps.len() {
        if watch.progress.is_cancelled() {
            end.stopped = true;
            break;
        }
        watch.at.store(i, Ordering::Relaxed);
        let forge = place.forge.map(|(f, _)| f);
        match step(&end.plan.steps[i], place.repo, forge, &watch.progress).await {
            Ok(run) => {
                end.run = run.or(end.run);
                end.done += 1;
            }
            Err(e) => {
                end.stopped = matches!(
                    e,
                    StepError::Git(GitError::Cancelled) | StepError::Forge(GitError::Cancelled)
                );
                let paused = place.repo.in_progress().await;
                end.conflicts = matches!(paused, Ok(Some(_)));
                end.failed = Some(e);
                break;
            }
        }
    }
    Ok(end)
}

/// The branch the step was confirmed for is still the one checked out, and a pull or push still
/// goes where that said.
async fn same_branch(p: &Planned, repo: &Repo) -> Result<(), StepError> {
    let now = repo.status().await?.branch;
    let same_place = match &p.act {
        Act::Pull { from, .. } => now.upstream.as_ref() == Some(from),
        // None: the server's branch was never seen here, so there is nothing to compare.
        Act::Push { to, .. } => {
            let target = repo.push_target().await;
            target.is_none_or(|t| t.name == *to)
        }
        _ => true,
    };
    match now.head == p.branch && same_place {
        true => Ok(()),
        false => Err(StepError::Said(
            "The checked-out branch is not the one this flow was confirmed for".into(),
        )),
    }
}

async fn step(
    p: &Planned,
    repo: &Repo,
    forge: Option<&dyn Forge>,
    progress: &Progress,
) -> Result<Option<StartedRun>, StepError> {
    if matches!(
        p.act,
        Act::Pull { .. } | Act::Merge { .. } | Act::Push { .. } | Act::Tag { .. }
    ) {
        same_branch(p, repo).await?;
    }
    match &p.act {
        Act::Fetch => repo.fetch_all(Mode::User, progress).await?,
        Act::Switch { branch, from } => {
            let to = match from {
                None => To::Branch(branch.clone()),
                Some(remote) => To::Remote {
                    remote: remote.clone(),
                    local: branch.clone(),
                },
            };
            if repo.switch_to(&to, &Changes::AsGitDoes).await? == Switched::Blocked {
                return Err(StepError::Said(format!(
                    "Your uncommitted changes are in the way of switching to {branch}. Commit or stash them first"
                )));
            }
        }
        Act::Pull { how, .. } => repo.pull(*how, progress).await.map_err(|e| {
            match is_diverged_error(&e) {
                true => StepError::Said(
                    "This branch and the one on the server have both changed, and your settings only allow pulling when one simply follows the other".into(),
                ),
                false => e.into(),
            }
        })?,
        Act::Merge { full, .. } => repo.merge(full).await?,
        Act::Push { first, .. } => repo.push_branch_with(!first, false, false, progress).await?,
        Act::Tag { name, message } => {
            let message = Some(message.as_str()).filter(|m| !m.is_empty());
            repo.create_tag(name, "HEAD", message).await?;
        }
        Act::PushTag { name, remote } => repo.push_tag(remote, name, progress).await?,
        Act::StartRun {
            workflow,
            on,
            inputs,
            ..
        } => {
            let gone = || StepError::Said("CI runs can't be started for this repository".into());
            return start_run(forge.ok_or_else(gone)?, workflow, on, inputs)
                .await
                .map(Some);
        }
        Act::Command { program, args } => {
            let mut own = Runner::new(program, &repo.root, repo.git.log.clone());
            own.say_output = true;
            own.env = own_language();
            own.run_streaming_async(args.iter().map(String::as_str), Mode::User, progress)
                .await?;
        }
    }
    Ok(None)
}

/// [`Runner`] asks programs for plain English so git's answers can be read. A person's own
/// program is not read, and gets the language it would have in their terminal.
fn own_language() -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let lang = std::env::var_os("LANG");
    let all = std::env::var_os("LC_ALL").or(lang.clone());
    let set = [("LANG", lang), ("LC_ALL", all)];
    set.into_iter()
        .filter_map(|(k, v)| Some((k.into(), v?)))
        .collect()
}

async fn start_run(
    forge: &dyn Forge,
    workflow: &str,
    on: &str,
    inputs: &[(String, String)],
) -> Result<StartedRun, StepError> {
    let all = forge.workflows(on).await.map_err(StepError::Forge)?;
    let found = dispatch::find(&all, workflow);
    let found = found.ok_or_else(|| {
        StepError::Said(format!(
            "There is no workflow called {workflow} that can be started on {on}"
        ))
    })?;
    let values = dispatch::fill(found, inputs).map_err(|e| StepError::Said(e.to_string()))?;
    let new = NewRun {
        workflow: found.clone(),
        on: on.to_string(),
        values,
    };
    forge.start_run(&new).await.map_err(StepError::Forge)
}

#[cfg(test)]
mod tests;
