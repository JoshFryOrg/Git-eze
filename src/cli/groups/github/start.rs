//! `run workflows` and `run start`: starting a CI run by hand, through the same reads, checks and
//! `Forge` call as the app's dialog.

use super::*;
use crate::cli::args::RunCmd;
use crate::forge::NewRun;
use crate::forge::dispatch::{self, FillError, RunInput, Workflow};
use crate::git::repo::Repo;

/// The branch or tag as the server names it: the one given, else the checked-out branch.
pub(crate) async fn place(given: Option<&str>, repo: &Repo) -> Result<String, CliError> {
    if let Some(on) = given {
        return Ok(on.to_string());
    }
    let st = repo.status().await.map_err(CliError::git)?;
    let remotes = repo.remotes().await.map_err(CliError::git)?;
    let head = st.branch.head.ok_or_else(|| {
        CliError::new(exit::PRECONDITION, "no_branch", "no branch is checked out")
            .hint("name the branch or tag with --ref")
    })?;
    Ok(crate::git::refs::on_server(
        &head,
        st.branch.upstream.as_deref(),
        &remotes,
    ))
}

/// `NAME=VALUE` arguments as pairs.
pub(crate) fn pairs(inputs: &[String]) -> Result<Vec<(String, String)>, CliError> {
    let one = |i: &String| match i.split_once('=') {
        Some((n, v)) if !n.is_empty() => Ok((n.to_string(), v.to_string())),
        _ => Err(usage(format!("{i:?} is not NAME=VALUE"))),
    };
    inputs.iter().map(one).collect()
}

fn usage(what: String) -> CliError {
    CliError::new(exit::USAGE, "usage", what)
        .hint("`run workflows` lists what can be started and the values each asks for")
}

fn input_json(i: &RunInput) -> serde_json::Value {
    json!({"name": i.name, "description": i.description, "kind": i.kind, "required": i.required,
        "default": i.default, "options": i.options})
}

fn listed(repo: &str, on: &str, all: &[Workflow]) -> Outcome {
    let plain = crate::app::unusual::plain;
    let mut lines = Vec::new();
    for w in all {
        lines.push(format!("{}  {}", plain(name(w)), plain(&w.path)));
        for i in &w.inputs {
            let mut l = format!("  --input {}=", plain(&i.name));
            l.push_str(&match i.options.is_empty() {
                true => plain(&i.default),
                false => format!("[{}]", plain(&i.options.join("|"))),
            });
            if i.required {
                l.push_str("  (needed)");
            }
            lines.push(l);
        }
    }
    if lines.is_empty() {
        lines.push(format!("nothing can be started by hand on {}", plain(on)));
    }
    let shown: Vec<_> = all
        .iter()
        .map(|w| {
            json!({"id": w.id, "name": name(w), "path": w.path,
            "inputs": w.inputs.iter().map(input_json).collect::<Vec<_>>()})
        })
        .collect();
    Outcome::new(
        json!({"repo": repo, "ref": on, "workflows": shown}),
        lines.join("\n"),
    )
}

/// GitLab's pipeline has no name of its own.
fn name(w: &Workflow) -> &str {
    match w.name.is_empty() {
        true => "pipeline",
        false => &w.name,
    }
}

/// The workflow meant: the one named, or the only one there is.
fn chosen<'a>(all: &'a [Workflow], what: Option<&str>, on: &str) -> Result<&'a Workflow, CliError> {
    let missing = |m: String| CliError::new(exit::NOT_FOUND, "not_found", m);
    match (what, all) {
        (_, []) => Err(missing(format!("nothing can be started by hand on {on}"))),
        (Some(w), _) => dispatch::find(all, w)
            .or_else(|| all.iter().find(|a| a.name.is_empty() && w == "pipeline"))
            .ok_or_else(|| missing(format!("no workflow {w:?} can be started on {on}"))),
        (None, [one]) => Ok(one),
        (None, _) => Err(usage("name the workflow to start".into())),
    }
}

pub(crate) async fn start_with(
    cmd: &RunCmd,
    gh: &dyn Forge,
    (repo, on): (&str, &str),
    cx: &Context,
) -> Result<Outcome, CliError> {
    if !gh.capabilities().start_runs {
        return Err(unsupported_here("starting CI runs"));
    }
    let all = gh.workflows(on).await.map_err(gh_err)?;
    let RunCmd::Start {
        workflow, inputs, ..
    } = cmd
    else {
        return Ok(listed(repo, on, &all));
    };
    let w = chosen(&all, workflow.as_deref(), on)?;
    let values = dispatch::fill(w, &pairs(inputs)?).map_err(|e: FillError| usage(e.to_string()))?;
    let sent: serde_json::Map<_, _> = values
        .iter()
        .map(|v| (v.name.clone(), v.value.clone().into()))
        .collect();
    let mut data = json!({"repo": repo, "workflow": name(w), "ref": on, "inputs": sent,
        "dry_run": cx.dry_run});
    cx.confirm(
        format!("this starts {} in {repo} on {on}", name(w)),
        data.clone(),
    )?;
    let new = NewRun {
        workflow: w.clone(),
        on: on.to_string(),
        values,
    };
    let run = gh.start_run(&new).await.map_err(gh_err)?;
    data["run"] = json!(run.id);
    data["url"] = json!(run.url);
    let said = match cx.dry_run {
        true => format!("would start {} on {on}", name(w)),
        false => format!("started {} on {on} {}", name(w), run.url),
    };
    Ok(Outcome::new(data, said.trim_end().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::github::Gh;
    use crate::forge::github::dispatch::tests::{FILES, LIST};
    use crate::forge::github::fake::FakeGh;
    use crate::git::{CommandLog, Wait as _};

    fn cx(yes: bool, dry_run: bool) -> Context {
        Context {
            repo_arg: None,
            log: CommandLog::default(),
            echo: false,
            yes,
            dry_run,
            interactive_auth: false,
            quiet_progress: true,
        }
    }

    fn start(workflow: &str, inputs: &[&str]) -> RunCmd {
        RunCmd::Start {
            workflow: Some(workflow.into()),
            on: None,
            inputs: inputs.iter().map(|i| i.to_string()).collect(),
        }
    }

    #[test]
    fn a_run_starts_only_with_yes_and_good_values() {
        let f = FakeGh::new();
        f.answer("workflow-list", LIST);
        f.answer("api-graphql", FILES);
        let gh = Gh::new(&f.program, f.dir.path(), CommandLog::default(), "o/r");
        let go =
            |cmd: &RunCmd, yes: bool| start_with(cmd, &gh, ("o/r", "main"), &cx(yes, false)).wait();
        let starts = || {
            f.calls()
                .iter()
                .filter(|c| c.contains("dispatches"))
                .count()
        };

        let all = go(&RunCmd::Workflows { on: None }, false).unwrap();
        assert_eq!(all.data["workflows"][0]["inputs"][1]["kind"], "choice");
        assert!(
            all.human
                .contains("--input level=[info|warning|debug]  (needed)")
        );

        let good = start("deploy.yml", &["version=1.2"]);
        let e = go(&good, false).unwrap_err();
        assert_eq!(e.exit, exit::NEEDS_CONFIRM);
        assert!(
            e.message.contains("Release in o/r on main"),
            "{}",
            e.message
        );
        for (bad, code) in [
            (start("Release", &[]), exit::USAGE),
            (start("Release", &["version=1", "level=loud"]), exit::USAGE),
            (start("Release", &["version"]), exit::USAGE),
            (start("CI", &[]), exit::NOT_FOUND),
        ] {
            assert_eq!(go(&bad, true).unwrap_err().exit, code);
        }
        assert_eq!(starts(), 0, "nothing started so far");
        let out = go(&good, true).unwrap();
        assert_eq!(starts(), 1);
        assert_eq!(out.data["inputs"]["version"], "1.2");
    }

    #[test]
    fn a_provider_that_cannot_says_so() {
        use crate::forge::{Capabilities, fake::FakeForge};
        let f = FakeForge::new(Capabilities::NONE);
        let list = RunCmd::Workflows { on: None };
        let e = start_with(&list, &f, ("o/r", "main"), &cx(true, false)).wait();
        assert_eq!(e.unwrap_err().code, "unsupported");
        assert!(f.calls().is_empty());
    }
}
