//! Explain a commit (plan feature 5): its message and filtered diff, summarised with the points
//! a reader should know.

use serde_json::Value;

use crate::ai::context::{self, Limits, Prepared};
use crate::ai::{AiError, Request, Task};
use crate::git::repo::Repo;
use crate::git::{GitError, Mode};

pub const SCHEMA: &str = r#"{"type":"object","properties":{"summary":{"type":"string"},"points":{"type":"array","items":{"type":"string"}}},"required":["summary","points"],"additionalProperties":false}"#;

pub const INSTRUCTIONS: &str = "Explain the commit in <message> and <diff> to a developer who \
has not seen it: one short paragraph saying what it does and why, then the points worth \
knowing (behaviour changes, risks, follow-ups), each one sentence.";

#[derive(Clone, Debug, Default)]
pub struct Input {
    pub rev: String,
    pub message: String,
    pub diff: Prepared,
}

pub async fn gather(repo: &Repo, rev: &str, limits: &Limits) -> Result<Input, GitError> {
    let msg = repo
        .git
        .run_async(
            ["log", "-1", "--no-color", "--format=%B", rev, "--"],
            Mode::Background,
        )
        .await?;
    Ok(Input {
        rev: rev.into(),
        message: String::from_utf8_lossy(&msg).trim().to_string(),
        diff: context::filter(context::commit_changes(repo, rev).await?, limits),
    })
}

pub fn request(i: &Input) -> Request {
    Request {
        task: Task::ExplainDiff,
        input: super::compose(
            INSTRUCTIONS,
            &[("message", &i.message), ("diff", &i.diff.text)],
        ),
        schema: SCHEMA,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Explained {
    pub summary: String,
    pub points: Vec<String>,
}

impl Explained {
    pub fn text(&self) -> String {
        let mut out = self.summary.clone();
        for p in &self.points {
            out.push_str(&format!("\n- {p}"));
        }
        out
    }
}

pub fn parse(v: &Value) -> Result<Explained, AiError> {
    Ok(Explained {
        summary: super::str_field(v, "summary")?.trim().to_string(),
        points: super::str_list(v, "points"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_summary_and_points() {
        let e = parse(&json!({"summary": " Adds x. ", "points": ["a", ""]})).unwrap();
        assert_eq!(e.text(), "Adds x.\n- a");
        assert!(parse(&json!({"points": []})).is_err());
    }
}
