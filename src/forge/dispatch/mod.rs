//! Starting a CI run by hand ([`Forge::workflows`](super::Forge::workflows),
//! [`Forge::start_run`](super::Forge::start_run)): what can be started on a branch or tag, the
//! values it asks for, and the one check of what was filled in that the app, the command line and
//! saved flows all make. Each provider's own file format is read by its backend.

pub mod yaml;

/// Something a user can start by hand: a GitHub workflow that allows it, or GitLab's pipeline.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Workflow {
    /// What the provider starts it by (GitHub: the workflow's number; empty for GitLab).
    pub id: String,
    pub name: String,
    /// The file it is written in, within the repository.
    pub path: String,
    pub inputs: Vec<RunInput>,
}

/// What kind of value an input takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum InputKind {
    #[default]
    Text,
    /// One of [`RunInput::options`].
    Choice,
    /// `true` or `false`.
    YesNo,
    Number,
    /// A JSON list, such as `["a", "b"]` (GitLab).
    List,
}

/// One value a workflow asks for before it starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunInput {
    pub name: String,
    pub description: String,
    pub kind: InputKind,
    pub required: bool,
    /// The value used when none is given; empty when the file gives none.
    pub default: String,
    pub options: Vec<String>,
    /// A GitLab CI/CD variable, sent as one, not one of the file's declared inputs.
    pub variable: bool,
}

impl RunInput {
    /// The value a form starts with: the default, else the first choice, else "no".
    pub fn start_value(&self) -> String {
        match self.kind {
            _ if !self.default.is_empty() => self.default.clone(),
            InputKind::Choice if self.required => self.options.first().cloned().unwrap_or_default(),
            InputKind::YesNo => "false".into(),
            _ => String::new(),
        }
    }
}

/// A filled-in value, checked, with how it is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filled {
    pub name: String,
    pub value: String,
    pub kind: InputKind,
    pub variable: bool,
}

/// A run to start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewRun {
    pub workflow: Workflow,
    /// The branch or tag it runs on.
    pub on: String,
    pub values: Vec<Filled>,
}

/// The run that was started; a provider that does not say which leaves both empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartedRun {
    pub id: Option<u64>,
    pub url: String,
}

/// Why the values cannot be used. The app has its own words for each.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FillError {
    #[error("{0} is needed")]
    Missing(String),
    #[error("{name} must be one of: {}", options.join(", "))]
    NotAnOption { name: String, options: Vec<String> },
    #[error("{0} must be true or false")]
    NotYesNo(String),
    #[error("{0} must be a number")]
    NotANumber(String),
    #[error("{0} must be a JSON list, such as [\"a\", \"b\"]")]
    NotAList(String),
    #[error("this workflow has no input called {0}")]
    Unknown(String),
}

/// Checks `given` (name and value) against what `w` asks for. A value left empty is not sent, so
/// the workflow's own default applies.
pub fn fill(w: &Workflow, given: &[(String, String)]) -> Result<Vec<Filled>, FillError> {
    if let Some((n, _)) = given
        .iter()
        .find(|(n, _)| !w.inputs.iter().any(|i| i.name == *n))
    {
        return Err(FillError::Unknown(n.clone()));
    }
    let mut out = Vec::new();
    for i in &w.inputs {
        // The last one given wins, as with any repeated option.
        let value = given.iter().rev().find(|(n, _)| *n == i.name);
        let value = value.map(|(_, v)| v.as_str()).unwrap_or_default();
        if value.trim().is_empty() {
            if i.required && i.default.is_empty() {
                return Err(FillError::Missing(i.name.clone()));
            }
            continue;
        }
        check(i, value)?;
        out.push(Filled {
            name: i.name.clone(),
            value: value.to_string(),
            kind: i.kind,
            variable: i.variable,
        });
    }
    Ok(out)
}

fn check(i: &RunInput, value: &str) -> Result<(), FillError> {
    let name = || i.name.clone();
    match i.kind {
        InputKind::Choice if !i.options.iter().any(|o| o == value) => Err(FillError::NotAnOption {
            name: name(),
            options: i.options.clone(),
        }),
        InputKind::YesNo if !matches!(value, "true" | "false") => Err(FillError::NotYesNo(name())),
        InputKind::Number if value.trim().parse::<serde_json::Number>().is_err() => {
            Err(FillError::NotANumber(name()))
        }
        InputKind::List if serde_json::from_str::<Vec<serde_json::Value>>(value).is_err() => {
            Err(FillError::NotAList(name()))
        }
        _ => Ok(()),
    }
}

/// The workflow a person means by `what`: its name, its file's name or path, or its number.
pub fn find<'a>(all: &'a [Workflow], what: &str) -> Option<&'a Workflow> {
    let file = |w: &Workflow| w.path == what || w.path.rsplit('/').next() == Some(what);
    all.iter()
        .find(|w| w.name == what)
        .or_else(|| all.iter().find(|w| file(w) || w.id == what))
        .or_else(|| all.iter().find(|w| w.name.eq_ignore_ascii_case(what)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str, kind: InputKind) -> RunInput {
        RunInput {
            name: name.into(),
            kind,
            ..Default::default()
        }
    }

    fn given(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn values_are_checked_against_what_is_asked() {
        let w = Workflow {
            inputs: vec![
                RunInput {
                    required: true,
                    ..input("version", InputKind::Text)
                },
                RunInput {
                    options: vec!["test".into(), "live".into()],
                    default: "test".into(),
                    required: true,
                    ..input("where", InputKind::Choice)
                },
                input("dry", InputKind::YesNo),
                input("count", InputKind::Number),
                input("tags", InputKind::List),
            ],
            ..Default::default()
        };
        let ok = fill(&w, &given(&[("version", "1.2"), ("dry", "true")])).unwrap();
        let sent: Vec<_> = ok.iter().map(|f| (&*f.name, &*f.value)).collect();
        assert_eq!(sent, [("version", "1.2"), ("dry", "true")]);
        let no = |v: &[(&str, &str)]| {
            let mut all = vec![("version", "1")];
            all.extend(v);
            fill(&w, &given(&all)).unwrap_err()
        };
        assert_eq!(fill(&w, &[]), Err(FillError::Missing("version".into())));
        assert_eq!(
            no(&[("version", " ")]),
            FillError::Missing("version".into())
        );
        assert!(matches!(
            no(&[("where", "x")]),
            FillError::NotAnOption { .. }
        ));
        assert_eq!(no(&[("dry", "yes")]), FillError::NotYesNo("dry".into()));
        assert_eq!(
            no(&[("count", "1x")]),
            FillError::NotANumber("count".into())
        );
        assert_eq!(no(&[("tags", "a,b")]), FillError::NotAList("tags".into()));
        assert_eq!(no(&[("typo", "1")]), FillError::Unknown("typo".into()));
        assert_eq!(w.inputs[1].start_value(), "test");
        assert_eq!(w.inputs[2].start_value(), "false");
    }

    #[test]
    fn a_workflow_is_found_by_name_file_or_number() {
        let w = |id: &str, name: &str, path: &str| Workflow {
            id: id.into(),
            name: name.into(),
            path: path.into(),
            ..Default::default()
        };
        let all = [
            w("7", "Release", ".github/workflows/deploy.yml"),
            w("8", "deploy.yml", ".github/workflows/x.yml"),
        ];
        assert_eq!(find(&all, "release").unwrap().id, "7");
        assert_eq!(find(&all, "deploy.yml").unwrap().id, "8", "a name first");
        assert_eq!(find(&all, ".github/workflows/deploy.yml").unwrap().id, "7");
        assert_eq!(find(&all, "7").unwrap().id, "7");
        assert_eq!(find(&all, "nope"), None);
    }
}
