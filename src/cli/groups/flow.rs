//! Saved flows: `flow list|show|plan|run`, through the same reads, plan and runner as the app
//! (`app::flows`). A repository's flow is run only as the plan that was looked at: `flow plan`
//! names it, and `flow run` is given that name.

use serde_json::{Value, json};

use super::github::open_forge;
use super::github::start::pairs;
use super::sync::with_progress;
use crate::app::flows::file::{self, FileError, Loaded, REPO_FILE};
use crate::app::flows::plan::{Asked, Place, Plan, PlanError};
use crate::app::flows::run::{self, Ended, NotStarted, StepError, Watch};
use crate::app::flows::{Flow, Owner, Step, values};
use crate::app::unusual::plain;
use crate::cli::args::{FlowCmd, FlowFrom, FlowPick};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::forge::Forge;
use crate::git::repo::Repo;

fn bad_file(owner: Owner, e: &FileError) -> CliError {
    let whose = match owner {
        Owner::Mine => "your saved flows can't be used".to_string(),
        Owner::Repository => format!("{REPO_FILE} can't be used"),
    };
    CliError::new(exit::PRECONDITION, "bad_flow_file", format!("{whose}: {e}"))
}

fn read(owner: Owner, repo: &Repo) -> Result<Loaded, FileError> {
    match owner {
        Owner::Mine => file::load_own(&file::own_file().ok_or(FileError::NoFolder)?),
        Owner::Repository => file::load_repo(&repo.root),
    }
}

fn word(owner: Owner) -> &'static str {
    match owner {
        Owner::Mine => "mine",
        Owner::Repository => "repository",
    }
}

/// The flow meant: the person's own first, unless `--from` says where to look.
fn pick(p: &FlowPick, repo: &Repo) -> Result<(Owner, Flow), CliError> {
    let places: &[Owner] = match p.from {
        Some(FlowFrom::Mine) => &[Owner::Mine],
        Some(FlowFrom::Repository) => &[Owner::Repository],
        None => &[Owner::Mine, Owner::Repository],
    };
    for owner in places {
        let all = read(*owner, repo).map_err(|e| bad_file(*owner, &e))?;
        if let Some(f) = all.find(&p.name) {
            return Ok((*owner, f.clone()));
        }
    }
    let what = format!("there is no flow {:?}", p.name);
    Err(CliError::new(exit::NOT_FOUND, "not_found", what).hint("`flow list` shows them"))
}

fn flow_json(owner: Owner, f: &Flow) -> Value {
    json!({"name": f.name, "from": word(owner), "asks": values::names(&f.steps), "steps": f.steps})
}

fn list(repo: &Repo) -> Outcome {
    let (mut flows, mut problems, mut lines) = (Vec::new(), Vec::new(), Vec::new());
    for owner in [Owner::Mine, Owner::Repository] {
        match read(owner, repo) {
            Ok(all) => {
                for f in &all.flows {
                    let (name, n) = (plain(&f.name), f.steps.len());
                    lines.push(format!("{name}  ({}, {n} steps)", word(owner)));
                    flows.push(flow_json(owner, f));
                }
            }
            // One unusable file does not hide the other's flows, and is never passed over.
            Err(e) => {
                lines.push(bad_file(owner, &e).message.clone());
                problems.push(json!({"from": word(owner), "problem": e.to_string()}));
            }
        }
    }
    if lines.is_empty() {
        lines.push("no saved flows".into());
    }
    Outcome::new(
        json!({"flows": flows, "problems": problems}),
        lines.join("\n"),
    )
}

fn step_line(s: &Step) -> String {
    let mut line = s.word().to_string();
    if let Ok(Value::Object(m)) = serde_json::to_value(s) {
        for (k, v) in m.iter().filter(|(k, _)| *k != "do") {
            let v = v.as_str().map_or_else(|| v.to_string(), str::to_string);
            line.push_str(&format!("  {k}: {}", plain(&v)));
        }
    }
    line
}

fn numbered(lines: impl Iterator<Item = String>) -> String {
    let lines = lines.enumerate();
    let all: Vec<_> = lines.map(|(i, l)| format!("{}. {l}", i + 1)).collect();
    all.join("\n")
}

fn plan_json(p: &Plan, cx: &Context) -> Value {
    json!({"flow": p.flow, "from": word(p.owner), "plan": p.id(), "steps": p.steps,
        "dry_run": cx.dry_run})
}

fn plan_text(p: &Plan) -> String {
    numbered(p.steps.iter().map(|s| plain(&s.command)))
}

fn plan_err(e: PlanError, owner: Owner) -> CliError {
    let code = |exit, code, e: &PlanError| CliError::new(exit, code, e.to_string());
    match e {
        PlanError::Git(e) => CliError::git(e),
        PlanError::File(e) => bad_file(owner, &e),
        PlanError::NoFlow(_) => code(exit::NOT_FOUND, "not_found", &e),
        PlanError::Value(_) => {
            code(exit::USAGE, "usage", &e).hint("give each value as --value NAME=VALUE")
        }
        PlanError::Flow(_) | PlanError::Step { .. } => code(exit::PRECONDITION, "cannot_run", &e),
    }
}

/// How each step ended; a flow that stopped early is an error that carries them all.
fn ended(end: Ended, cx: &Context) -> Result<Outcome, CliError> {
    let failed = end.failed.is_some();
    let state = |i: usize| match i.cmp(&end.done) {
        std::cmp::Ordering::Less => "done",
        std::cmp::Ordering::Equal if failed => "failed",
        _ => "not run",
    };
    let mut data = plan_json(&end.plan, cx);
    let states: Vec<_> = (0..end.plan.steps.len()).map(state).collect();
    data["states"] = json!(states);
    if let Some(run) = &end.run {
        data["run"] = json!({"id": run.id, "url": run.url});
    }
    let lines = end.plan.steps.iter().zip(&states);
    let lines = numbered(lines.map(|(s, st)| format!("{}  {st}", plain(&s.command))));
    if end.finished() {
        return Ok(Outcome::new(data, lines));
    }
    let n = end.done + 1;
    let Some(failed) = end.failed else {
        let what = format!("stopped before step {n}\n{lines}");
        return Err(CliError::new(exit::REFUSED, "stopped", what).with_data(data));
    };
    let mut e = match failed {
        StepError::Git(e) | StepError::Forge(e) => CliError::git(e),
        StepError::Said(t) => CliError::new(exit::REFUSED, "step_failed", t),
    };
    if end.conflicts {
        e.exit = exit::CONFLICT;
        e.code = "conflicts";
    }
    e.message = format!("step {n} failed: {}\n{lines}", e.message);
    Err(e.with_data(data))
}

pub async fn run(cmd: &FlowCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (settings, repo) = cx.open().await?;
    let (p, given, shown) = match cmd {
        FlowCmd::List => return Ok(list(&repo)),
        FlowCmd::Show(p) => {
            let (owner, f) = pick(p, &repo)?;
            let text = numbered(f.steps.iter().map(step_line));
            return Ok(Outcome::new(flow_json(owner, &f), text));
        }
        FlowCmd::Plan { flow, values } => (flow, values, None),
        FlowCmd::Run { flow, values, plan } => (flow, values, Some(plan)),
    };
    let (owner, flow) = pick(p, &repo)?;
    // The server is asked about only for a flow that uses it.
    let ci = |s: &Step| matches!(s, Step::StartRun { .. });
    let forge = match flow.steps.iter().any(ci) {
        true => Some(open_forge(cx).await?),
        false => None,
    };
    let own = file::own_file();
    let place = Place {
        repo: &repo,
        own: own.as_deref(),
        forge: forge
            .as_ref()
            .map(|(f, name, _)| (&**f as &dyn Forge, name.as_str())),
        pull_mode: settings.pull_mode,
    };
    let asked = Asked {
        owner,
        name: flow.name.clone(),
        values: pairs(given)?,
    };
    let plan = place.plan(&asked).await.map_err(|e| plan_err(e, owner))?;
    let data = plan_json(&plan, cx);
    let Some(looked_at) = shown else {
        let text = format!("{}\nplan {}", plan_text(&plan), plan.id());
        return Ok(Outcome::new(data, text));
    };
    if cx.dry_run {
        return Ok(Outcome::new(data, plan_text(&plan)));
    }
    let what = format!(
        "this runs {} in {}:\n{}",
        plain(&plan.flow),
        repo.root.display(),
        plan_text(&plan)
    );
    cx.confirm(what, data.clone())
        .map_err(|e| e.hint(format!("add --plan {} --yes to go ahead", plan.id())))?;
    let changed = |m: &str, plan: &Plan| {
        CliError::new(exit::PRECONDITION, "plan_changed", m)
            .hint("look at `flow plan` again, and give its name with --plan")
            .with_data(plan_json(plan, cx))
    };
    match looked_at {
        Some(id) if *id != plan.id() => {
            return Err(changed(
                "this is no longer the plan you looked at, so nothing was run",
                &plan,
            ));
        }
        None if owner == Owner::Repository => {
            return Err(changed(
                "a flow from the repository runs only as a plan you looked at, so nothing was run",
                &plan,
            ));
        }
        _ => {}
    }
    let end = with_progress(cx, |progress| {
        let watch = Watch::new(progress);
        let (asked, plan) = (&asked, &plan);
        async move { Ok(run::start(place, asked, plan, &watch).await) }
    })
    .await
    .map_err(CliError::git)?;
    match end {
        Ok(end) => ended(end, cx),
        Err(NotStarted::Plan(e)) => Err(plan_err(e, owner)),
        Err(NotStarted::Changed(now)) => Err(changed(
            "the flow or the repository just changed, so nothing was run",
            &now,
        )),
        Err(e @ NotStarted::Busy) => Err(CliError::new(exit::PRECONDITION, "busy", e.to_string())),
    }
}
