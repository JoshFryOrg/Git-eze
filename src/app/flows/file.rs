//! The flow file, one format in two places: `flows.toml` in the config folder (a person's own)
//! and [`REPO_FILE`] in a repository (git steps only).
//!
//! The repository's is hostile input: anyone who can push can change it. It is read whole or
//! refused whole. An unknown field or step, a step a repository may not hold, a name git could
//! misread or a character nobody can see refuses the file, and says why; nothing is skipped.

use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};
use toml::{Table, Value};

use super::{Flow, Owner, Step, hidden, valid_ref, values};
use crate::app::file_edit::{self, Eol, Format, Refusal, SaveError, Stamp};
use crate::app::unusual::plain;

/// Where a repository keeps the flows it shares.
pub const REPO_FILE: &str = ".git-eze/flows.toml";
/// The person's own, in the config folder.
const OWN_FILE: &str = "flows.toml";

const MAX_BYTES: u64 = 64 * 1024;
const MAX_FLOWS: usize = 50;
const MAX_STEPS: usize = 50;
const MAX_NAME: usize = 100;
const MAX_TEXT: usize = 1000;
const MAX_ARGS: usize = 100;
const VERSION: i64 = 1;

/// What is wrong with one flow. `Display` is what the app and the command line both say.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    #[error("it needs a name")]
    NoName,
    #[error("its name is too long, or holds a character that can't be seen")]
    BadFlowName,
    #[error("it has no steps")]
    NoSteps,
    #[error("it has more than {MAX_STEPS} steps")]
    TooManySteps,
    #[error("step {step}: {what}")]
    Step { step: usize, what: StepProblem },
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StepProblem {
    #[error("a flow in a repository can't run a program. Only your own flows can")]
    CommandHere,
    #[error("a flow in a repository can't start a CI run. Only your own flows can")]
    RunHere,
    #[error("there is no step called {0}")]
    UnknownStep(String),
    #[error("{0} is not something this step has")]
    UnknownField(String),
    #[error("{0} is missing")]
    Missing(&'static str),
    #[error("{0} is not the right kind of value")]
    WrongKind(&'static str),
    #[error("{0} is not a name git accepts")]
    BadRef(String),
    #[error("the text is too long, or holds a character that can't be seen")]
    BadText,
    #[error("the program itself can't hold a value asked for at run time")]
    AskedProgram,
}

/// Why a flow file is refused, or could not be read or written.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FileError {
    #[error("it is larger than a flow file can be")]
    TooBig,
    #[error("it is not plain text")]
    NotText,
    #[error("it is a link that leads out of the repository")]
    Outside,
    #[error("line {line}: {detail}")]
    Toml { line: usize, detail: String },
    #[error("it was made for a newer version of Git-eze")]
    Newer,
    #[error("{0} is not something a flow file has")]
    UnknownField(String),
    #[error("it needs `version = 1` and its flows as [[flow]]")]
    Shape,
    #[error("it has more than {MAX_FLOWS} flows")]
    TooMany,
    #[error("two flows are called {0}")]
    SameName(String),
    #[error("{flow}: {what}")]
    Flow { flow: String, what: Problem },
    #[error("it changed while you were looking. Look again before going on")]
    Changed,
    #[error("no settings folder could be found")]
    NoFolder,
    #[error("{0}")]
    Io(String),
}

/// A flow file as read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    pub flows: Vec<Flow>,
    /// SHA-256 of the file's bytes; empty when there is no file.
    pub digest: String,
    /// For writing back only over what was read.
    pub stamp: Option<Stamp>,
}

impl Loaded {
    pub fn find(&self, name: &str) -> Option<&Flow> {
        self.flows
            .iter()
            .find(|f| f.name == name)
            .or_else(|| self.flows.iter().find(|f| same(&f.name, name)))
    }
}

/// Names differing only in capitals are one name.
pub fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

pub fn own_file() -> Option<PathBuf> {
    crate::app::settings::config_dir().map(|d| d.join(OWN_FILE))
}

/// The person's own flows; none when there is no file yet.
pub fn load_own(path: &Path) -> Result<Loaded, FileError> {
    use std::io::Read as _;
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Loaded::default()),
        Err(e) => return Err(FileError::Io(e.to_string())),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| FileError::Io(e.to_string()))?;
    read(&bytes, Owner::Mine)
}

/// The flows the repository at `root` holds; none when it has no flow file.
pub fn load_repo(root: &Path) -> Result<Loaded, FileError> {
    match file_edit::read_head(root, REPO_FILE, MAX_BYTES + 1) {
        Ok(blob) => read(&blob.bytes, Owner::Repository),
        // A link to nowhere reads as missing: it holds nothing to run.
        Err(Refusal::Missing) => Ok(Loaded::default()),
        Err(e) => Err(refused(e)),
    }
}

fn refused(e: Refusal) -> FileError {
    match e {
        Refusal::Outside | Refusal::GitDir => FileError::Outside,
        Refusal::TooLarge => FileError::TooBig,
        Refusal::Binary | Refusal::NotUtf8 => FileError::NotText,
        Refusal::Missing => FileError::Io("it is not a file".into()),
        Refusal::Io(e) => FileError::Io(e),
    }
}

pub fn read(bytes: &[u8], owner: Owner) -> Result<Loaded, FileError> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(FileError::TooBig);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| FileError::NotText)?;
    Ok(Loaded {
        flows: parse(text, owner)?,
        digest: Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        stamp: Some(Stamp::of(bytes)),
    })
}

fn parse(text: &str, owner: Owner) -> Result<Vec<Flow>, FileError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut top: Table = text.parse().map_err(|e: toml::de::Error| {
        let at = e.span().map_or(0, |s| s.start.min(text.len()));
        let before = text.as_bytes()[..at].iter().filter(|b| **b == b'\n');
        FileError::Toml {
            line: before.count() + 1,
            detail: plain(e.message()),
        }
    })?;
    match top.remove("version") {
        Some(Value::Integer(VERSION)) => {}
        Some(Value::Integer(n)) if n > VERSION => return Err(FileError::Newer),
        _ => return Err(FileError::Shape),
    }
    let list = match top.remove("flow") {
        None => Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => return Err(FileError::Shape),
    };
    if let Some(k) = top.keys().next() {
        return Err(FileError::UnknownField(short(k)));
    }
    let flows = list
        .into_iter()
        .map(|f| read_flow(f, owner))
        .collect::<Result<Vec<_>, _>>()?;
    check_all(&flows, owner)?;
    Ok(flows)
}

fn read_flow(v: Value, owner: Owner) -> Result<Flow, FileError> {
    let Value::Table(mut t) = v else {
        return Err(FileError::Shape);
    };
    let name = match t.remove("name") {
        Some(Value::String(n)) => n,
        _ => return Err(problem("", Problem::NoName)),
    };
    let steps = match t.remove("step") {
        None => Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => return Err(problem(&name, Problem::NoSteps)),
    };
    if let Some(k) = t.keys().next() {
        return Err(FileError::UnknownField(short(k)));
    }
    if steps.len() > MAX_STEPS {
        return Err(problem(&name, Problem::TooManySteps));
    }
    let steps = steps
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            read_step(s, owner).map_err(|what| problem(&name, Problem::Step { step: i + 1, what }))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Flow { name, steps })
}

/// The start of a name, enough to find it by, with nothing hidden in it.
fn short(name: &str) -> String {
    plain(&name.chars().take(MAX_NAME).collect::<String>())
}

fn problem(name: &str, what: Problem) -> FileError {
    let flow = match name.trim().is_empty() {
        true => "a flow".into(),
        false => short(name),
    };
    FileError::Flow { flow, what }
}

fn text(t: &mut Table, key: &'static str) -> Result<Option<String>, StepProblem> {
    match t.remove(key) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(StepProblem::WrongKind(key)),
    }
}

fn needed(t: &mut Table, key: &'static str) -> Result<String, StepProblem> {
    text(t, key)?.ok_or(StepProblem::Missing(key))
}

fn read_step(v: Value, owner: Owner) -> Result<Step, StepProblem> {
    let Value::Table(mut t) = v else {
        return Err(StepProblem::Missing("do"));
    };
    let t = &mut t;
    let word = needed(t, "do")?;
    let step = match word.as_str() {
        // Said first, before its fields are looked at.
        "command" if owner == Owner::Repository => return Err(StepProblem::CommandHere),
        "start-run" if owner == Owner::Repository => return Err(StepProblem::RunHere),
        "fetch" => Step::Fetch,
        "pull" => Step::Pull,
        "push" => Step::Push,
        "switch" => Step::Switch {
            branch: needed(t, "branch")?,
        },
        "merge" => Step::Merge {
            branch: needed(t, "branch")?,
        },
        "tag" => Step::Tag {
            name: needed(t, "name")?,
            message: text(t, "message")?.unwrap_or_default(),
        },
        "push-tag" => Step::PushTag {
            name: needed(t, "name")?,
        },
        "start-run" => Step::StartRun {
            workflow: needed(t, "workflow")?,
            on: text(t, "on")?.unwrap_or_default(),
            inputs: read_inputs(t.remove("inputs"))?,
        },
        "command" => Step::Command {
            run: read_run(t.remove("run"))?,
        },
        other => return Err(StepProblem::UnknownStep(short(other))),
    };
    match t.keys().next() {
        Some(k) => Err(StepProblem::UnknownField(short(k))),
        None => Ok(step),
    }
}

fn read_inputs(v: Option<Value>) -> Result<Vec<(String, String)>, StepProblem> {
    let table = match v {
        None => return Ok(Vec::new()),
        Some(Value::Table(t)) => t,
        Some(_) => return Err(StepProblem::WrongKind("inputs")),
    };
    let one = |(k, v)| match v {
        Value::String(s) => Ok((k, s)),
        _ => Err(StepProblem::WrongKind("inputs")),
    };
    table.into_iter().map(one).collect()
}

fn read_run(v: Option<Value>) -> Result<Vec<String>, StepProblem> {
    let Some(v) = v else {
        return Err(StepProblem::Missing("run"));
    };
    let Value::Array(a) = v else {
        return Err(StepProblem::WrongKind("run"));
    };
    let one = |v| match v {
        Value::String(s) => Ok(s),
        _ => Err(StepProblem::WrongKind("run")),
    };
    a.into_iter().map(one).collect()
}

/// Every flow is one `owner` may have, and no two share a name.
pub fn check_all(flows: &[Flow], owner: Owner) -> Result<(), FileError> {
    if flows.len() > MAX_FLOWS {
        return Err(FileError::TooMany);
    }
    for (i, f) in flows.iter().enumerate() {
        check_flow(f, owner).map_err(|what| problem(&f.name, what))?;
        if flows[..i].iter().any(|o| same(&o.name, &f.name)) {
            return Err(FileError::SameName(short(&f.name)));
        }
    }
    Ok(())
}

/// The one check a flow passes before it is saved, shared or run, wherever it came from.
pub fn check_flow(f: &Flow, owner: Owner) -> Result<(), Problem> {
    if f.name.trim().is_empty() {
        return Err(Problem::NoName);
    }
    if f.name.trim() != f.name || f.name.chars().count() > MAX_NAME || hidden(&f.name) {
        return Err(Problem::BadFlowName);
    }
    match f.steps.len() {
        0 => return Err(Problem::NoSteps),
        n if n > MAX_STEPS => return Err(Problem::TooManySteps),
        _ => {}
    }
    for (i, s) in f.steps.iter().enumerate() {
        check_step(s, owner).map_err(|what| Problem::Step { step: i + 1, what })?;
    }
    Ok(())
}

fn check_step(s: &Step, owner: Owner) -> Result<(), StepProblem> {
    let line = |t: &str| match t.chars().count() <= MAX_TEXT && !hidden(t) {
        true => Ok(()),
        false => Err(StepProblem::BadText),
    };
    match s {
        Step::Command { .. } if owner == Owner::Repository => Err(StepProblem::CommandHere),
        Step::StartRun { .. } if owner == Owner::Repository => Err(StepProblem::RunHere),
        Step::Fetch | Step::Pull | Step::Push => Ok(()),
        Step::Switch { branch } | Step::Merge { branch } => check_name("branch", branch),
        Step::Tag { name, message } => check_name("name", name).and(line(message)),
        Step::PushTag { name } => check_name("name", name),
        Step::StartRun {
            workflow,
            on,
            inputs,
        } => {
            if workflow.trim().is_empty() {
                return Err(StepProblem::Missing("workflow"));
            }
            if !on.is_empty() {
                check_name("on", on)?;
            }
            if inputs.len() > MAX_ARGS {
                return Err(StepProblem::BadText);
            }
            line(workflow)?;
            inputs.iter().try_for_each(|(k, v)| line(k).and(line(v)))
        }
        Step::Command { run } => {
            let program = run.first().map(|p| p.trim()).unwrap_or_default();
            if program.is_empty() {
                return Err(StepProblem::Missing("run"));
            }
            let probe = [Step::Command {
                run: vec![String::new(), program.to_string()],
            }];
            if !values::names(&probe).is_empty() {
                return Err(StepProblem::AskedProgram);
            }
            if run.len() > MAX_ARGS {
                return Err(StepProblem::BadText);
            }
            run.iter().try_for_each(|a| line(a))
        }
    }
}

/// A branch or tag name, with what it asks for stood in for by a letter. A brace left over is a
/// value misspelt (`{Version}`), which git would take as it is.
fn check_name(field: &'static str, name: &str) -> Result<(), StepProblem> {
    if name.is_empty() {
        return Err(StepProblem::Missing(field));
    }
    let probe = [Step::PushTag { name: name.into() }];
    let stand_in: Vec<_> = values::names(&probe)
        .into_iter()
        .map(|n| (n, "x".to_string()))
        .collect();
    let filled = values::fill(name, &stand_in);
    match valid_ref(&filled) && !filled.contains(['{', '}']) {
        true => Ok(()),
        false => Err(StepProblem::BadRef(short(name))),
    }
}

/// The file that holds `flows`.
pub fn write(flows: &[Flow]) -> Result<String, FileError> {
    #[derive(serde::Serialize)]
    struct Out<'a> {
        version: i64,
        flow: Vec<OutFlow<'a>>,
    }
    #[derive(serde::Serialize)]
    struct OutFlow<'a> {
        name: &'a str,
        step: &'a [Step],
    }
    let flow = flows.iter().map(|f| OutFlow {
        name: &f.name,
        step: &f.steps,
    });
    let out = Out {
        version: VERSION,
        flow: flow.collect(),
    };
    let text = toml::to_string_pretty(&out).map_err(|e| FileError::Io(e.to_string()))?;
    match text.len() as u64 > MAX_BYTES {
        true => Err(FileError::TooBig),
        false => Ok(text),
    }
}

const FORMAT: Format = Format {
    bom: false,
    eol: Eol::Lf,
};

/// Saves the person's own flows over what was `read`; refused when the file changed since.
pub fn save_own(path: &Path, flows: &[Flow], read: &Loaded) -> Result<(), FileError> {
    check_all(flows, Owner::Mine)?;
    let text = write(flows)?;
    if read.stamp.is_none() && path.exists() {
        return Err(FileError::Changed);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| FileError::Io(e.to_string()))?;
    }
    file_edit::save_checked(path, &text, FORMAT, read.stamp)
        .map(|_| ())
        .map_err(not_saved)
}

fn not_saved(e: SaveError) -> FileError {
    match e {
        SaveError::Changed => FileError::Changed,
        SaveError::Io(e) => FileError::Io(e.to_string()),
    }
}

/// What sharing a flow would write, worked out before anything is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sharing {
    pub flow: Flow,
    /// Steps a repository may not hold, left out.
    pub left_out: usize,
    /// The repository already has a flow of this name, which this replaces.
    pub replaces: bool,
    all: Vec<Flow>,
    read: Loaded,
}

/// Works out sharing `flow` into the repository at `root`. A flow file that is refused is never
/// written over.
pub fn sharing(root: &Path, flow: &Flow) -> Result<Sharing, FileError> {
    let read = load_repo(root)?;
    let (flow, left_out) = flow.for_repository();
    let mut all = read.flows.clone();
    let at = all.iter().position(|f| same(&f.name, &flow.name));
    match at {
        Some(i) => all[i] = flow.clone(),
        None => all.push(flow.clone()),
    }
    check_all(&all, Owner::Repository)?;
    Ok(Sharing {
        flow,
        left_out,
        replaces: at.is_some(),
        all,
        read,
    })
}

/// Writes what [`sharing`] worked out. The file is left for the person to commit.
pub fn share(root: &Path, s: &Sharing) -> Result<(), FileError> {
    let text = write(&s.all)?;
    file_edit::write_in_tree(root, REPO_FILE, &text, FORMAT, s.read.stamp)
        .map_err(refused)?
        .map(|_| ())
        .map_err(not_saved)
}

#[cfg(test)]
mod tests;
