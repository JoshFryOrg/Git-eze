//! GitLab's side of starting a CI run: one pipeline per branch or tag, started through the REST
//! API with CI/CD variables and the file's declared inputs. GitLab's API does not list what a
//! pipeline asks for, so the CI file itself is read at the ref: the global `variables` with a
//! description (what GitLab's own "New pipeline" page fills in), and `spec: inputs`.
//!
//! Checked 2026-12-22 against GitLab's documentation: "Create a new pipeline" (`ref`,
//! `variables`, `inputs`, answer `id` and `web_url`), "Retrieve a raw file from a repository",
//! "Prefill variables in manual pipelines", "CI/CD inputs", and `glab api`.

use serde::Deserialize;

use super::{Gl, args};
use crate::forge::dispatch::{InputKind, NewRun, RunInput, StartedRun, Workflow, yaml};
use crate::git::{GitError, Mode};

const DEFAULT_FILE: &str = ".gitlab-ci.yml";

fn project(repo: &str) -> String {
    format!("projects/{}", args::encode_project(repo))
}

/// The CI file as it is at `on`. `-f` with a GET sends the ref as a query value, as it is.
fn file_args(host: &str, repo: &str, file: &str, on: &str) -> Vec<String> {
    let file = args::encode_project(file);
    let path = format!("{}/repository/files/{file}/raw", project(repo));
    let mut a = args::api_get(host, &path);
    a.extend(["-X", "GET", "-f"].map(str::to_string));
    a.push(format!("ref={on}"));
    a
}

fn start_args(host: &str, repo: &str, body: &std::path::Path) -> Vec<String> {
    let mut a = args::api_get(host, &format!("{}/pipeline", project(repo)));
    a.extend(["-X", "POST", "-H", "Content-Type: application/json"].map(str::to_string));
    a.push("--input".into());
    a.push(body.to_string_lossy().into_owned());
    a
}

/// The body: variables are text; a declared input has the type the file gives it.
fn start_body(new: &NewRun) -> String {
    use serde_json::{Map, Value, json};
    let mut inputs = Map::new();
    let mut variables = Vec::new();
    for v in &new.values {
        if v.variable {
            variables.push(json!({"key": v.name, "value": v.value}));
            continue;
        }
        let typed = match v.kind {
            InputKind::Text | InputKind::Choice => None,
            _ => serde_json::from_str::<Value>(v.value.trim()).ok(),
        };
        inputs.insert(
            v.name.clone(),
            typed.unwrap_or_else(|| v.value.clone().into()),
        );
    }
    let mut body = json!({"ref": new.on, "variables": variables});
    // Left out when there are none: an older server does not know the word.
    if !inputs.is_empty() {
        body["inputs"] = Value::Object(inputs);
    }
    body.to_string()
}

fn options(n: &yaml::Node) -> Vec<String> {
    let all = n.get("options").map(|o| o.items()).unwrap_or_default();
    let texts = all.iter().filter_map(|n| n.text());
    texts.map(str::to_string).collect()
}

/// `spec: inputs` (in the header, before `---`): one without a default is needed.
fn declared(docs: &[yaml::Node]) -> Vec<RunInput> {
    let Some(asked) = docs
        .first()
        .and_then(|d| d.get("spec"))
        .and_then(|s| s.get("inputs"))
    else {
        return Vec::new();
    };
    let one = |(name, i): &(String, yaml::Node)| {
        let text = |k: &str| i.get(k).and_then(|n| n.text()).unwrap_or_default();
        let options = options(i);
        let default = i.get("default");
        RunInput {
            name: name.clone(),
            description: text("description").trim().to_string(),
            kind: match text("type") {
                _ if !options.is_empty() => InputKind::Choice,
                "boolean" => InputKind::YesNo,
                "number" => InputKind::Number,
                "array" => InputKind::List,
                _ => InputKind::Text,
            },
            required: default.is_none(),
            // A list's default stays the file's: it is not text to edit.
            default: text("default").to_string(),
            options,
            variable: false,
        }
    };
    asked.pairs().iter().map(one).collect()
}

/// The global variables that say what they are for.
fn prefilled(docs: &[yaml::Node]) -> Vec<RunInput> {
    let Some(vars) = docs.last().and_then(|d| d.get("variables")) else {
        return Vec::new();
    };
    let one = |(name, v): &(String, yaml::Node)| {
        let description = v.get("description")?.text()?.trim().to_string();
        let options = options(v);
        Some(RunInput {
            name: name.clone(),
            description,
            kind: match options.is_empty() {
                true => InputKind::Text,
                false => InputKind::Choice,
            },
            required: false,
            default: v
                .get("value")
                .and_then(|n| n.text())
                .unwrap_or_default()
                .to_string(),
            options,
            variable: true,
        })
    };
    vars.pairs().iter().filter_map(one).collect()
}

/// What a pipeline of this CI file asks for.
pub fn read_inputs(text: &str) -> Result<Vec<RunInput>, String> {
    let docs = yaml::read(text)?;
    let mut all = declared(&docs);
    all.extend(prefilled(&docs));
    Ok(all)
}

pub(super) async fn workflows(gl: &Gl, on: &str) -> Result<Vec<Workflow>, GitError> {
    #[derive(Deserialize)]
    struct Project {
        ci_config_path: Option<String>,
    }
    let view = gl.read(args::project_view(&gl.host, &gl.repo)).await?;
    let p: Project = serde_json::from_slice(&view).map_err(|e| GitError::Parse {
        what: "glab api",
        detail: e.to_string(),
    })?;
    let path = p.ci_config_path.filter(|p| !p.trim().is_empty());
    let path = path.unwrap_or_else(|| DEFAULT_FILE.into());
    let mut w = Workflow {
        path: path.clone(),
        ..Default::default()
    };
    // The project keeps its CI file on another server or in another project: a pipeline can be
    // started, with what it asks for left to that file.
    if path.contains("://") || path.contains('@') {
        return Ok(vec![w]);
    }
    let text = match gl.read(file_args(&gl.host, &gl.repo, &path, on)).await {
        Ok(t) => t,
        // No CI file on this ref: nothing to start.
        Err(GitError::Failed { stderr, .. }) if stderr.contains("404") => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    w.inputs = read_inputs(&String::from_utf8_lossy(&text)).map_err(|e| GitError::Parse {
        what: "the CI file",
        detail: e,
    })?;
    Ok(vec![w])
}

pub(super) async fn start(gl: &Gl, new: &NewRun) -> Result<StartedRun, GitError> {
    #[derive(Deserialize)]
    struct Made {
        id: u64,
        #[serde(default)]
        web_url: String,
    }
    let body = Gl::file(&start_body(new))?;
    let args = start_args(&gl.host, &gl.repo, &body.path);
    let out = gl.runner.run_async(args, Mode::User).await?;
    // A dry run answers with nothing.
    if out.trim_ascii().is_empty() {
        return Ok(StartedRun::default());
    }
    let m: Made = serde_json::from_slice(&out).map_err(|e| GitError::Parse {
        what: "glab api",
        detail: e.to_string(),
    })?;
    Ok(StartedRun {
        id: Some(m.id),
        url: m.web_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::Forge as _;
    use crate::forge::dispatch::fill;
    use crate::forge::gitlab::fake::FakeGlab;
    use crate::git::{CommandLog, Wait as _};

    const FILE: &str = include_str!("fixtures/gitlab-ci.yml");

    #[test]
    fn a_pipeline_asks_for_its_inputs_and_described_variables() {
        let rows: Vec<String> = read_inputs(FILE)
            .unwrap()
            .iter()
            .map(|i| {
                format!(
                    "{} {:?} {} [{}] {:?} {}",
                    i.name, i.kind, i.required, i.default, i.options, i.variable
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                "version Text true [] [] false",
                "size Choice false [small] [\"small\", \"big\"] false",
                "tries Number false [2] [] false",
                "NOTE Text false [] [] true",
                "DEPLOY_ENVIRONMENT Choice false [staging] [\"production\", \"staging\"] true",
            ]
        );
        assert_eq!(read_inputs("test:\n  script: [x]\n"), Ok(Vec::new()));
    }

    fn gl(f: &FakeGlab) -> Gl {
        let log = CommandLog::default();
        Gl::new(&f.program, f.dir.path(), log, None, "g/p", None)
    }

    #[test]
    fn a_pipeline_starts_with_typed_values_from_a_file() {
        let f = FakeGlab::new();
        f.answer("api-g%2Fp", r#"{"ci_config_path": null}"#);
        f.answer("api-raw", FILE);
        f.answer(
            "api-pipeline",
            r#"{"id":61,"iid":21,"status":"pending","web_url":"https://gitlab.com/g/p/-/pipelines/61"}"#,
        );
        let gl = gl(&f);
        let all = gl.workflows("main").wait().unwrap();
        assert_eq!((all.len(), all[0].path.as_str()), (1, ".gitlab-ci.yml"));
        let read = &f.calls()[1];
        assert!(
            read.replace('"', "").ends_with("/raw -X GET -f ref=main"),
            "{read}"
        );
        let given = [("version", "007"), ("tries", "3"), ("NOTE", "5")];
        let given = given.map(|(a, b)| (a.to_string(), b.to_string()));
        let new = NewRun {
            values: fill(&all[0], &given).unwrap(),
            workflow: all[0].clone(),
            on: "main".into(),
        };
        let body: serde_json::Value = serde_json::from_str(&start_body(&new)).unwrap();
        assert_eq!(
            body,
            serde_json::json!({"ref": "main", "inputs": {"version": "007", "tries": 3},
                "variables": [{"key": "NOTE", "value": "5"}]})
        );
        let run = gl.start_run(&new).wait().unwrap();
        assert_eq!(run.id, Some(61));
        assert_eq!(run.url, "https://gitlab.com/g/p/-/pipelines/61");
        assert!(!f.calls().last().unwrap().contains("007"));
    }

    #[test]
    fn no_ci_file_is_nothing_to_start_and_one_elsewhere_asks_for_nothing() {
        let f = FakeGlab::new();
        f.answer("api-g%2Fp", r#"{"ci_config_path": ""}"#);
        f.fail("api-raw", "glab: 404 File Not Found (HTTP 404)");
        assert_eq!(gl(&f).workflows("main").wait().unwrap(), []);
        f.answer("api-g%2Fp", r#"{"ci_config_path": "ci.yml@other/project"}"#);
        let all = gl(&f).workflows("main").wait().unwrap();
        assert!(all.len() == 1 && all[0].inputs.is_empty());
    }
}
