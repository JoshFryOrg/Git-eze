//! Saved flows: a named list of steps run with one press, such as a release
//! (`decisions/release-flows.md`). A person's own flows live in the app's config folder and may
//! run a program or start a CI run; a repository's flow file holds git steps only, and is read as
//! something a stranger wrote ([`file`]). [`plan`] turns a flow into exactly what will run,
//! [`run`] runs that and nothing else.

pub mod file;
pub mod plan;
pub mod run;
pub mod values;

use serde::Serialize;

/// One thing a flow does. Names and text may hold values asked for when it runs (`{version}`,
/// see [`values`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "do", rename_all = "kebab-case")]
pub enum Step {
    /// Fetches every remote.
    Fetch,
    Switch {
        branch: String,
    },
    Pull,
    /// Merges `branch` into the checked-out one.
    Merge {
        branch: String,
    },
    Push,
    Tag {
        name: String,
        /// An annotated tag when given.
        #[serde(skip_serializing_if = "String::is_empty")]
        message: String,
    },
    PushTag {
        name: String,
    },
    /// A person's own flows only: it does something outside git.
    StartRun {
        workflow: String,
        /// The branch or tag; empty for the checked-out branch.
        #[serde(skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(skip_serializing_if = "Vec::is_empty", serialize_with = "as_table")]
        inputs: Vec<(String, String)>,
    },
    /// A person's own flows only: one program and its arguments, never a shell line.
    Command {
        run: Vec<String>,
    },
}

/// Name and value pairs as a table, as the flow file and `--json` hold them.
fn as_table<S: serde::Serializer>(pairs: &[(String, String)], s: S) -> Result<S::Ok, S::Error> {
    s.collect_map(pairs.iter().map(|(k, v)| (k, v)))
}

impl Step {
    /// Its word in a flow file and on the command line.
    pub fn word(&self) -> &'static str {
        match self {
            Step::Fetch => "fetch",
            Step::Switch { .. } => "switch",
            Step::Pull => "pull",
            Step::Merge { .. } => "merge",
            Step::Push => "push",
            Step::Tag { .. } => "tag",
            Step::PushTag { .. } => "push-tag",
            Step::StartRun { .. } => "start-run",
            Step::Command { .. } => "command",
        }
    }

    /// Whether a repository's flow file may hold it: git steps only (D1).
    pub fn git_only(&self) -> bool {
        !matches!(self, Step::StartRun { .. } | Step::Command { .. })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Flow {
    pub name: String,
    pub steps: Vec<Step>,
}

impl Flow {
    /// The flow as a repository may hold it, and how many steps that leaves out.
    pub fn for_repository(&self) -> (Flow, usize) {
        let steps: Vec<Step> = self
            .steps
            .iter()
            .filter(|s| s.git_only())
            .cloned()
            .collect();
        let left_out = self.steps.len() - steps.len();
        let name = self.name.clone();
        (Flow { name, steps }, left_out)
    }
}

/// Whose flow it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Owner {
    /// The person's own, from the config folder.
    Mine,
    /// From the flow file in the repository.
    Repository,
}

/// The branch or tag name `name` is one git accepts (`git check-ref-format`, its rules in full)
/// and cannot be taken for an option or a revision expression.
pub fn valid_ref(name: &str) -> bool {
    let bad =
        |c: char| c.is_control() || matches!(c, ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\');
    !name.is_empty()
        && name.len() <= 250
        && name != "@"
        && name != "HEAD"
        && !name.starts_with('-')
        && !name.ends_with('.')
        && !name.contains("..")
        && !name.contains("@{")
        && !name.chars().any(bad)
        && !hidden(name)
        && name
            .split('/')
            .all(|p| !p.is_empty() && !p.starts_with('.') && !p.ends_with(".lock"))
}

/// Whether `text` holds a character a reader cannot see, or a line end.
pub fn hidden(text: &str) -> bool {
    text.chars()
        .any(|c| c.is_control() || crate::app::unusual::classify(c).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_git_would_refuse_or_misread_are_refused() {
        for ok in [
            "main",
            "release/1.2",
            "v1.0.0-rc.1",
            "origin/develop",
            "@x",
            "ünï",
        ] {
            assert!(valid_ref(ok), "{ok}");
        }
        for bad in [
            "",
            "-f",
            "--force",
            "a b",
            "a..b",
            "a~1",
            "a^",
            "a:b",
            "a?",
            "a*",
            "a[",
            "a\\b",
            "@",
            "HEAD",
            "a@{1}",
            "/a",
            "a/",
            "a//b",
            ".a",
            "a/.b",
            "a.",
            "a.lock",
            "a.lock/b",
            "a\n",
            "a\u{202e}b",
            "a\u{200b}",
            "a\u{7f}",
        ] {
            assert!(!valid_ref(bad), "{bad:?}");
        }
        assert!(!valid_ref(&"a".repeat(251)));
    }

    #[test]
    fn a_shared_flow_keeps_git_steps_only() {
        let flow = Flow {
            name: "Release".into(),
            steps: vec![
                Step::Fetch,
                Step::Command {
                    run: vec!["npm".into(), "test".into()],
                },
                Step::Push,
                Step::StartRun {
                    workflow: "Release".into(),
                    on: String::new(),
                    inputs: Vec::new(),
                },
            ],
        };
        let (shared, left_out) = flow.for_repository();
        assert_eq!(shared.steps, [Step::Fetch, Step::Push]);
        assert_eq!(left_out, 2);
    }
}
