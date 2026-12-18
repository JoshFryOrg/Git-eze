//! Stash message (plan feature 8): from a short filtered diff of the uncommitted changes.

use serde_json::Value;

use crate::ai::context::{self, Limits, Prepared};
use crate::ai::{AiError, Request, Task};
use crate::git::GitError;
use crate::git::repo::Repo;

pub const SCHEMA: &str = r#"{"type":"object","properties":{"message":{"type":"string","maxLength":72}},"required":["message"],"additionalProperties":false}"#;

pub const INSTRUCTIONS: &str = "Write a short stash message (at most 72 characters, one line) \
that says what the uncommitted changes in <diff> are about, so they can be found later.";

/// The uncommitted changes (staged and not) against HEAD, filtered, with a small total cap.
pub async fn gather(repo: &Repo) -> Result<Prepared, GitError> {
    let limits = Limits {
        total: 40 * 1024,
        ..Limits::default()
    };
    Ok(context::filter(
        context::changes(repo, &["HEAD"]).await?,
        &limits,
    ))
}

pub fn request(diff: &Prepared) -> Request {
    Request {
        task: Task::StashMessage,
        input: super::compose(INSTRUCTIONS, &[("diff", &diff.text)]),
        schema: SCHEMA,
    }
}

pub fn parse(v: &Value) -> Result<String, AiError> {
    let m: String = super::str_field(v, "message")?
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .take(72)
        .collect();
    if m.is_empty() {
        return Err(AiError::new(
            crate::ai::ErrorKind::NoStructuredOutput,
            "Claude returned an empty message.",
        ));
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn one_line_capped() {
        assert_eq!(
            parse(&json!({"message": "WIP search\nmore"})).unwrap(),
            "WIP search"
        );
        assert_eq!(
            parse(&json!({"message": "x".repeat(90)})).unwrap().len(),
            72
        );
        assert!(parse(&json!({"message": ""})).is_err());
    }
}
