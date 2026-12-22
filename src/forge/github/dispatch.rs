//! GitHub's side of starting a CI run: a workflow says `on: workflow_dispatch` when it can be
//! started by hand, with the values it asks for. The workflows and their files at one ref are
//! read in two calls (`gh workflow list --json`, one `gh api graphql` for the whole folder);
//! starting one is GitHub's dispatch endpoint with the values in a file, whose answer names the
//! run (`gh workflow run` prints no machine output).
//!
//! Checked 2026-12-22 against GitHub's REST reference ("Create a workflow dispatch event"), its
//! workflow syntax page and gh 2.108.0.

use serde::Deserialize;

use super::Gh;
use crate::forge::dispatch::{InputKind, NewRun, RunInput, StartedRun, Workflow, yaml};
use crate::git::ops::MessageFile;
use crate::git::{GitError, Mode};

const FILES_QUERY: &str = "query($owner:String!,$name:String!,$at:String!){repository(owner:$owner,name:$name){object(expression:$at){... on Tree{entries{path object{... on Blob{text}}}}}}}";

/// The enabled workflows (gh leaves disabled ones out).
fn list_args(repo: &str) -> Vec<String> {
    ["workflow", "list", "-R", repo, "--limit", "100"]
        .into_iter()
        .chain(["--json", "id,name,path"])
        .map(str::to_string)
        .collect()
}

/// Every file of `.github/workflows` at `on`, in one call. `-f` sends text as it is: a ref is
/// never read as a number or a file name.
fn files_args(repo: &str, on: &str) -> Vec<String> {
    let (owner, name) = repo.split_once('/').unwrap_or((repo, ""));
    let mut a = vec!["api".to_string(), "graphql".into()];
    for f in [
        format!("query={FILES_QUERY}"),
        format!("owner={owner}"),
        format!("name={name}"),
        format!("at={on}:.github/workflows"),
    ] {
        a.extend(["-f".into(), f]);
    }
    a
}

fn start_args(repo: &str, workflow: &str, body: &std::path::Path) -> Vec<String> {
    vec![
        "api".into(),
        format!("repos/{repo}/actions/workflows/{workflow}/dispatches"),
        "-X".into(),
        "POST".into(),
        "--input".into(),
        body.to_string_lossy().into_owned(),
    ]
}

/// The body: GitHub takes every value as text and checks it against the workflow itself.
fn start_body(new: &NewRun) -> String {
    let inputs: serde_json::Map<String, serde_json::Value> = new
        .values
        .iter()
        .map(|v| (v.name.clone(), v.value.clone().into()))
        .collect();
    serde_json::json!({"ref": new.on, "inputs": inputs, "return_run_details": true}).to_string()
}

fn parsed<T: serde::de::DeserializeOwned>(what: &'static str, b: &[u8]) -> Result<T, GitError> {
    serde_json::from_slice(b).map_err(|e| GitError::Parse {
        what,
        detail: e.to_string(),
    })
}

/// What `on: workflow_dispatch` asks for; `None` when the file does not allow starting by hand.
pub fn read_inputs(text: &str) -> Result<Option<Vec<RunInput>>, String> {
    let docs = yaml::read(text)?;
    let Some(on) = docs.first().and_then(|d| d.get("on")) else {
        return Ok(None);
    };
    const BY_HAND: &str = "workflow_dispatch";
    let named = on.text() == Some(BY_HAND)
        || on.items().iter().any(|i| i.text() == Some(BY_HAND))
        || on.get(BY_HAND).is_some();
    if !named {
        return Ok(None);
    }
    let asked = on.get(BY_HAND).and_then(|d| d.get("inputs"));
    let one = |(name, i): &(String, yaml::Node)| {
        let text = |k: &str| i.get(k).and_then(|n| n.text()).unwrap_or_default();
        RunInput {
            name: name.clone(),
            description: text("description").trim().to_string(),
            kind: match text("type") {
                "choice" => InputKind::Choice,
                "boolean" => InputKind::YesNo,
                "number" => InputKind::Number,
                // `string`, `environment` (its name), or none.
                _ => InputKind::Text,
            },
            required: i.get("required").is_some_and(|n| n.is_true()),
            default: match text("type") {
                "boolean" => text("default").to_ascii_lowercase(),
                _ => text("default").to_string(),
            },
            options: i
                .get("options")
                .map(|o| o.items().iter().filter_map(|n| n.text()))
                .into_iter()
                .flatten()
                .map(str::to_string)
                .collect(),
            variable: false,
        }
    };
    Ok(Some(
        asked
            .map(|n| n.pairs().iter().map(one).collect())
            .unwrap_or_default(),
    ))
}

/// The workflows that can be started by hand, from gh's list and the files at the ref. One whose
/// file cannot be read is left out: what it asks for is not known.
fn startable(list: &[u8], files: &[u8]) -> Result<Vec<Workflow>, GitError> {
    #[derive(Deserialize)]
    struct Listed {
        id: u64,
        name: String,
        path: String,
    }
    let list: Vec<Listed> = parsed("gh workflow list", list)?;
    let files: serde_json::Value = parsed("gh api graphql", files)?;
    let entries = files.pointer("/data/repository/object/entries");
    let entries = entries.and_then(|e| e.as_array()).cloned();
    let entries = entries.unwrap_or_default();
    let text_of = |path: &str| {
        let e = entries.iter().find(|e| e["path"] == path)?;
        e.pointer("/object/text")?.as_str()
    };
    Ok(list
        .into_iter()
        .filter_map(|w| {
            let inputs = match read_inputs(text_of(&w.path)?) {
                Ok(i) => i?,
                Err(e) => {
                    tracing::warn!("cannot read the workflow {}: {e}", w.path);
                    return None;
                }
            };
            Some(Workflow {
                id: w.id.to_string(),
                name: w.name,
                path: w.path,
                inputs,
            })
        })
        .collect())
}

/// Reads the answer; an older server answers with nothing at all.
fn started(out: &[u8]) -> Result<StartedRun, GitError> {
    #[derive(Deserialize)]
    struct Made {
        workflow_run_id: Option<u64>,
        html_url: Option<String>,
    }
    if out.trim_ascii().is_empty() {
        return Ok(StartedRun::default());
    }
    let m: Made = parsed("gh api", out)?;
    Ok(StartedRun {
        id: m.workflow_run_id,
        url: m.html_url.unwrap_or_default(),
    })
}

pub(super) async fn workflows(gh: &Gh, on: &str) -> Result<Vec<Workflow>, GitError> {
    let list = gh.read(list_args(&gh.repo)).await?;
    if list.trim_ascii().is_empty() || list.trim_ascii() == b"[]" {
        return Ok(Vec::new());
    }
    let files = gh.read(files_args(&gh.repo, on)).await?;
    startable(&list, &files)
}

pub(super) async fn start(gh: &Gh, new: &NewRun) -> Result<StartedRun, GitError> {
    let body = MessageFile::new(&start_body(new)).map_err(|e| GitError::Other(e.to_string()))?;
    let args = start_args(&gh.repo, &new.workflow.id, &body.path);
    started(&gh.runner.run_async(args, Mode::User).await?)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::forge::Forge as _;
    use crate::forge::dispatch::fill;
    use crate::forge::github::fake::FakeGh;
    use crate::git::{CommandLog, Wait as _};

    pub(crate) const LIST: &str = include_str!("fixtures/workflow_list.json");
    pub(crate) const FILES: &str = include_str!("fixtures/workflow_files.json");
    pub(crate) const STARTED: &str = include_str!("fixtures/workflow_started.json");

    #[test]
    fn a_workflow_says_what_it_asks_for() {
        let i = read_inputs(include_str!("fixtures/workflow.yml"))
            .unwrap()
            .unwrap();
        let rows: Vec<String> = i
            .iter()
            .map(|i| {
                format!(
                    "{} {:?} {} [{}] {:?}",
                    i.name, i.kind, i.required, i.default, i.options
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                "version Text true [] []",
                "level Choice true [warning] [\"info\", \"warning\", \"debug\"]",
                "print_tags YesNo false [true] []",
                "attempts Number false [3] []",
                "where Text false [] []",
            ]
        );
        assert_eq!(i[0].description, "The version, such as 1.2.3");
        for by_hand in [
            "on: workflow_dispatch",
            "on: [push, workflow_dispatch]",
            "'on':\n  push:\n  workflow_dispatch:\n",
        ] {
            assert_eq!(read_inputs(by_hand), Ok(Some(Vec::new())), "{by_hand}");
        }
        assert_eq!(read_inputs("on: [push]\njobs: {}"), Ok(None));
        assert_eq!(read_inputs(""), Ok(None));
        assert!(read_inputs("on: [push").is_err());
    }

    #[test]
    fn only_what_can_be_started_is_listed_and_the_values_go_in_a_file() {
        let f = FakeGh::new();
        f.answer("workflow-list", LIST);
        f.answer("api-graphql", FILES);
        let gh = Gh::new(&f.program, f.dir.path(), CommandLog::default(), "o/r");
        let all = gh.workflows("feat/x").wait().unwrap();
        let names: Vec<_> = all.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(names, ["Release"], "CI has no workflow_dispatch");
        assert_eq!(all[0].inputs.len(), 5);
        assert!(f.calls()[1].contains("at=feat/x:.github/workflows"));

        let given = [("version".to_string(), "--1 \"x\" & y".to_string())];
        let new = NewRun {
            values: fill(&all[0], &given).unwrap(),
            workflow: all[0].clone(),
            on: "feat/x".into(),
        };
        let body: serde_json::Value = serde_json::from_str(&start_body(&new)).unwrap();
        assert_eq!(body["ref"], "feat/x");
        assert_eq!(body["inputs"]["version"], "--1 \"x\" & y");
        assert_eq!(gh.start_run(&new).wait().unwrap(), StartedRun::default());
        let call = f.calls().pop().unwrap();
        assert!(call.contains("repos/o/r/actions/workflows/11/dispatches -X POST --input"));
        assert!(!call.contains("--1"), "typed text is never an argument");
    }

    #[test]
    fn the_answer_names_the_run() {
        let s = started(STARTED.as_bytes()).unwrap();
        assert_eq!(s.id, Some(22_334_455));
        assert_eq!(s.url, "https://github.com/o/r/actions/runs/22334455");
        assert!(started(b"nonsense").is_err());
    }

    #[test]
    fn a_dry_run_starts_nothing() {
        let f = FakeGh::new();
        let mut gh = Gh::new(&f.program, f.dir.path(), CommandLog::default(), "o/r");
        gh.runner.dry_run = true;
        assert!(gh.start_run(&NewRun::default()).wait().is_ok());
        assert!(f.calls().is_empty());
    }
}
