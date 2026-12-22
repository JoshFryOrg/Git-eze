//! Exactly what a flow will do in this repository, now: every step with its values filled in, the
//! branch it acts on, where it pushes and the command it runs. This is what a person confirms,
//! and [`super::run`] runs nothing that is not in it.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest as _, Sha256};

use super::file::{self, FileError, Loaded, Problem};
use super::values::{self, ValueError, fill};
use super::{Flow, Owner, Step, valid_ref};
use crate::forge::Forge;
use crate::git::GitError;
use crate::git::branch_ops::PullMode;
use crate::git::push_config::PushConfig;
use crate::git::refs::{RefKind, on_server, split_remote};
use crate::git::repo::Repo;

/// What a plan is worked out from, read once.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// The checked-out branch; `None` when there is none (a detached HEAD).
    pub head: Option<String>,
    /// Local branches, each with what it follows.
    pub branches: Vec<(String, Option<String>)>,
    pub remote_branches: Vec<String>,
    pub remotes: Vec<String>,
    pub tags: Vec<String>,
    pub pull_mode: PullMode,
    pub push: PushConfig,
    /// The repository's name on its server, when CI runs can be started there.
    pub ci: Option<String>,
    pub root: PathBuf,
    /// `PATH`, to find programs on.
    pub path: Option<OsString>,
}

impl Facts {
    pub async fn read(
        repo: &Repo,
        forge: Option<(&dyn Forge, &str)>,
        pull_mode: PullMode,
    ) -> Result<Self, GitError> {
        let mut f = Self {
            remotes: repo.remotes().await?,
            pull_mode,
            push: repo.push_config().await?,
            ci: forge
                .filter(|(f, _)| f.capabilities().start_runs)
                .map(|(_, name)| name.to_string()),
            root: repo.root.clone(),
            path: std::env::var_os("PATH"),
            ..Default::default()
        };
        for r in repo.refs().await? {
            match r.kind {
                RefKind::Branch => {
                    if r.is_head {
                        f.head = Some(r.name.clone());
                    }
                    f.branches.push((r.name, r.upstream));
                }
                RefKind::Remote => f.remote_branches.push(r.name),
                RefKind::Tag => f.tags.push(r.name),
                RefKind::Stash => {}
            }
        }
        Ok(f)
    }

    /// The remote a push without one goes to, as `Repo::default_remote` picks it.
    fn remote(&self) -> Option<&String> {
        let origin = self.remotes.iter().find(|r| *r == "origin");
        origin.or(self.remotes.first())
    }

    fn follows(&self, branch: &str) -> Option<&String> {
        let (_, up) = self.branches.iter().find(|(b, _)| b == branch)?;
        up.as_ref()
    }

    fn follow(&mut self, branch: &str, upstream: String) {
        match self.branches.iter_mut().find(|(b, _)| b == branch) {
            Some((_, up)) => *up = Some(upstream),
            None => self.branches.push((branch.into(), Some(upstream))),
        }
    }
}

/// One step as it will run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "do", rename_all = "kebab-case")]
pub enum Act {
    Fetch,
    Switch {
        branch: String,
        /// The remote branch it is made from, when it is not here yet.
        #[serde(skip_serializing_if = "Option::is_none")]
        from: Option<String>,
    },
    Pull {
        from: String,
        #[serde(skip)]
        how: PullMode,
    },
    Merge {
        branch: String,
        /// Its full name, so a tag of the same name is never merged instead.
        full: String,
    },
    Push {
        to: String,
        /// The branch follows nothing yet: this push makes it follow `to`.
        first: bool,
    },
    Tag {
        name: String,
        #[serde(skip_serializing_if = "String::is_empty")]
        message: String,
    },
    PushTag {
        name: String,
        remote: String,
    },
    StartRun {
        repository: String,
        workflow: String,
        #[serde(rename = "ref")]
        on: String,
        #[serde(serialize_with = "super::as_table")]
        inputs: Vec<(String, String)>,
    },
    Command {
        program: PathBuf,
        args: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Planned {
    #[serde(flatten)]
    pub act: Act,
    /// The branch that will be checked out when it runs.
    pub branch: Option<String>,
    /// The command line, or what is asked of the server.
    pub command: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub flow: String,
    pub owner: Owner,
    pub values: Vec<(String, String)>,
    pub steps: Vec<Planned>,
    /// SHA-256 of the flow file it came from.
    pub file: String,
}

impl Plan {
    /// Names this exact plan: any change to the file, the values or a step gives another.
    pub fn id(&self) -> String {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        let hash = Sha256::digest(&bytes);
        hash.iter().take(8).map(|b| format!("{b:02x}")).collect()
    }
}

/// Why a step can't be planned.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Cant {
    #[error("there is no branch called {0} here. If it is new on the server, fetch first")]
    NoBranch(String),
    #[error("no branch is checked out")]
    NotOnBranch,
    #[error("{0} is already the checked-out branch, so there is nothing to merge")]
    Itself(String),
    #[error("{0} follows no branch on a server, so there is nothing to pull")]
    NoUpstream(String),
    #[error("this repository has no server to push to")]
    NoRemote,
    #[error("git's settings here send a push somewhere other than {0}, or change what is pushed")]
    PushElsewhere(String),
    #[error("there is already a tag called {0}")]
    TagExists(String),
    #[error("there is no tag called {0}")]
    NoTag(String),
    #[error("CI runs can't be started for this repository")]
    NoCi,
    #[error("the program {0} was not found")]
    NoProgram(String),
    #[error("{0} is not a name git accepts")]
    BadRef(String),
}

#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error("The flow file can't be used: {0}")]
    File(FileError),
    #[error("There is no flow called {0}")]
    NoFlow(String),
    #[error("This flow can't be run: {0}")]
    Flow(Problem),
    #[error("{0}")]
    Value(ValueError),
    #[error("Step {step} can't run: {what}")]
    Step { step: usize, what: Cant },
    #[error("{0}")]
    Git(GitError),
}

/// Which flow is meant, and the values it asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub owner: Owner,
    pub name: String,
    pub values: Vec<(String, String)>,
}

/// What planning and running both need besides the flow.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    pub repo: &'a Repo,
    /// The person's own flow file.
    pub own: Option<&'a Path>,
    /// The server and the repository's name there.
    pub forge: Option<(&'a dyn Forge, &'a str)>,
    pub pull_mode: PullMode,
}

impl Place<'_> {
    pub fn load(&self, owner: Owner) -> Result<Loaded, FileError> {
        match owner {
            Owner::Mine => file::load_own(self.own.ok_or(FileError::NoFolder)?),
            Owner::Repository => file::load_repo(&self.repo.root),
        }
    }

    /// Reads the flow and the repository afresh, and plans.
    pub async fn plan(&self, asked: &Asked) -> Result<Plan, PlanError> {
        let read = self.load(asked.owner).map_err(PlanError::File)?;
        let missing = || PlanError::NoFlow(crate::app::unusual::plain(&asked.name));
        let flow = read.find(&asked.name).ok_or_else(missing)?;
        let facts = Facts::read(self.repo, self.forge, self.pull_mode);
        let facts = facts.await.map_err(PlanError::Git)?;
        let steps = plan(flow, asked.owner, &asked.values, facts)?;
        Ok(Plan {
            flow: flow.name.clone(),
            owner: asked.owner,
            values: values::check(&flow.steps, &asked.values).map_err(PlanError::Value)?,
            steps,
            file: read.digest,
        })
    }
}

/// Every step as it will run, or the first that can't.
pub fn plan(
    flow: &Flow,
    owner: Owner,
    given: &[(String, String)],
    mut facts: Facts,
) -> Result<Vec<Planned>, PlanError> {
    file::check_flow(flow, owner).map_err(PlanError::Flow)?;
    let values = values::check(&flow.steps, given).map_err(PlanError::Value)?;
    let one =
        |(i, s)| step(s, &values, &mut facts).map_err(|what| PlanError::Step { step: i + 1, what });
    flow.steps.iter().enumerate().map(one).collect()
}

/// Plans one step and notes in `f` what the repository will hold after it.
fn step(s: &Step, values: &[(String, String)], f: &mut Facts) -> Result<Planned, Cant> {
    let named = |text: &str| {
        let name = fill(text, values);
        match valid_ref(&name) {
            true => Ok(name),
            false => Err(Cant::BadRef(crate::app::unusual::plain(&name))),
        }
    };
    let head = f.head.clone();
    let on_branch = || head.clone().ok_or(Cant::NotOnBranch);
    let act = match s {
        Step::Fetch => Act::Fetch,
        Step::Switch { branch } => {
            let branch = named(branch)?;
            let here = f.branches.iter().any(|(b, _)| *b == branch);
            let from = match here {
                true => None,
                false => {
                    let on = f.remote().map(|r| format!("{r}/{branch}"));
                    let on = on.filter(|b| f.remote_branches.contains(b));
                    Some(on.ok_or_else(|| Cant::NoBranch(branch.clone()))?)
                }
            };
            if let Some(from) = &from {
                f.follow(&branch, from.clone());
            }
            f.head = Some(branch.clone());
            Act::Switch { branch, from }
        }
        Step::Pull => {
            let b = on_branch()?;
            let from = f.follows(&b).cloned().ok_or(Cant::NoUpstream(b))?;
            Act::Pull {
                from,
                how: f.pull_mode,
            }
        }
        Step::Merge { branch } => {
            let branch = named(branch)?;
            if on_branch()? == branch {
                return Err(Cant::Itself(branch));
            }
            let kind = match f.branches.iter().any(|(b, _)| *b == branch) {
                true => "heads",
                false if f.remote_branches.contains(&branch) => "remotes",
                false => return Err(Cant::NoBranch(branch)),
            };
            let full = format!("refs/{kind}/{branch}");
            Act::Merge { branch, full }
        }
        Step::Push => {
            let b = on_branch()?;
            match f.follows(&b).cloned() {
                Some(to) => {
                    let place = split_remote(&to, &f.remotes);
                    match place.is_some_and(|p| f.push.to_upstream(&b, p)) {
                        true => Act::Push { to, first: false },
                        false => return Err(Cant::PushElsewhere(to)),
                    }
                }
                None => {
                    let remote = f.remote().ok_or(Cant::NoRemote)?;
                    let to = format!("{remote}/{b}");
                    if !f.push.as_named(remote) {
                        return Err(Cant::PushElsewhere(to));
                    }
                    f.follow(&b, to.clone());
                    Act::Push { to, first: true }
                }
            }
        }
        Step::Tag { name, message } => {
            let name = named(name)?;
            if f.tags.contains(&name) {
                return Err(Cant::TagExists(name));
            }
            f.tags.push(name.clone());
            let message = fill(message, values);
            Act::Tag { name, message }
        }
        Step::PushTag { name } => {
            let name = named(name)?;
            if !f.tags.contains(&name) {
                return Err(Cant::NoTag(name));
            }
            let remote = f.remote().ok_or(Cant::NoRemote)?.clone();
            if !f.push.as_named(&remote) {
                return Err(Cant::PushElsewhere(remote));
            }
            Act::PushTag { name, remote }
        }
        Step::StartRun {
            workflow,
            on,
            inputs,
        } => {
            let repository = f.ci.clone().ok_or(Cant::NoCi)?;
            let on = match on.is_empty() {
                false => named(on)?,
                true => {
                    let b = on_branch()?;
                    on_server(&b, f.follows(&b).map(String::as_str), &f.remotes)
                }
            };
            let filled = |(k, v): &(String, String)| (k.clone(), fill(v, values));
            Act::StartRun {
                repository,
                workflow: workflow.clone(),
                on,
                inputs: inputs.iter().map(filled).collect(),
            }
        }
        Step::Command { run } => {
            let name = run.first().map(String::as_str).unwrap_or_default();
            let program = find_program(name, &f.root, f.path.as_deref());
            let program = program.ok_or_else(|| Cant::NoProgram(name.to_string()))?;
            let args = run.iter().skip(1).map(|a| fill(a, values)).collect();
            Act::Command { program, args }
        }
    };
    Ok(Planned {
        command: command(&act, head.as_deref(), &f.remotes),
        act,
        branch: head,
    })
}

/// The command a step runs, as a person would type it.
fn command(act: &Act, head: Option<&str>, remotes: &[String]) -> String {
    match act {
        Act::Fetch => "git fetch --all --prune".into(),
        Act::Switch { branch, from: None } => format!("git switch {branch}"),
        Act::Switch {
            branch,
            from: Some(from),
        } => format!("git switch -c {branch} --track {from}"),
        Act::Pull { how, .. } => {
            let args = how.args().iter().filter(|a| **a != "--progress");
            args.fold("git".into(), |all, a| format!("{all} {a}"))
        }
        Act::Merge { branch, .. } => format!("git merge {branch}"),
        Act::Push { first: false, .. } => "git push".into(),
        Act::Push { to, .. } => {
            let remote = split_remote(to, remotes).map_or(&**to, |(r, _)| r);
            format!("git push -u {remote} {}", head.unwrap_or("HEAD"))
        }
        Act::Tag { name, message } => match message.is_empty() {
            true => format!("git tag {name}"),
            false => shown("git", &["tag", "-a", name, "-m", message]),
        },
        Act::PushTag { name, remote } => format!("git push {remote} refs/tags/{name}"),
        Act::StartRun {
            repository,
            workflow,
            on,
            inputs,
        } => {
            let mut t = format!("start {workflow} in {repository} on {on}");
            for (k, v) in inputs {
                t.push_str(&format!(", {k}={v}"));
            }
            t
        }
        Act::Command { program, args } => {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            shown(&program.to_string_lossy(), &args)
        }
    }
}

/// A command line with every word that needs it in quotes, so where one argument ends and the
/// next begins can be seen.
fn shown(program: &str, args: &[&str]) -> String {
    let word = |w: &str| {
        let bare = |c: char| c.is_alphanumeric() || "-_./\\:=@+,%".contains(c);
        match !w.is_empty() && w.chars().all(bare) {
            true => w.to_string(),
            false => format!("\"{}\"", w.replace('"', "\\\"")),
        }
    };
    let mut out = word(program);
    for a in args {
        out.push(' ');
        out.push_str(&word(a));
    }
    out
}

/// The program `name` means: a path (from the repository's folder when it is not a full one), else
/// the first on `PATH`. The full path is what the preview shows and what runs, so nothing put on
/// `PATH`, or in the current folder, in between is run instead.
pub fn find_program(name: &str, root: &Path, path: Option<&OsStr>) -> Option<PathBuf> {
    let usable = |p: &PathBuf| can_run(p);
    let named =
        |dir: &Path| -> Vec<PathBuf> { endings(name).iter().map(|n| dir.join(n)).collect() };
    if name.contains(['/', '\\']) {
        return named(root).into_iter().find(usable);
    }
    let dirs: Vec<PathBuf> = path.into_iter().flat_map(std::env::split_paths).collect();
    // A relative folder on PATH means whatever folder the app happens to be in.
    let mut dirs = dirs.iter().filter(|d| d.is_absolute());
    dirs.find_map(|d| named(d).into_iter().find(usable))
}

/// The file names `name` can have: on Windows a program's ending may be left out.
fn endings(name: &str) -> Vec<String> {
    const RUN: [&str; 4] = [".exe", ".com", ".cmd", ".bat"];
    let lower = name.to_ascii_lowercase();
    if !cfg!(windows) || RUN.iter().any(|e| lower.ends_with(e)) {
        return vec![name.to_string()];
    }
    RUN.iter().map(|e| format!("{name}{e}")).collect()
}

fn can_run(p: &Path) -> bool {
    let Ok(m) = std::fs::metadata(p) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if m.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    m.is_file()
}

#[cfg(test)]
mod tests;
