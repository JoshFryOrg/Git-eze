//! Explain a failed git command (plan feature 3): git's own error text (never file content)
//! and the repository's state, explained in plain words with next steps. A suggested command is
//! shown, never run.

use serde_json::Value;

use crate::ai::{AiError, Request, Task};

pub const SCHEMA: &str = r#"{"type":"object","properties":{"explanation":{"type":"string"},"steps":{"type":"array","items":{"type":"string"}},"command":{"type":"string"}},"required":["explanation","steps"],"additionalProperties":false}"#;

pub const INSTRUCTIONS: &str = "A git command failed in a desktop Git client. Explain in two or \
three plain sentences what went wrong, for someone who is not a git expert, then list the steps \
to fix it. If one git command fixes it, give it in command (it is shown to the user, never run). \
Never suggest a command that loses work without saying so in the steps.";

/// The failure: the command line as logged, its exit code and stderr, and where the repository
/// is (branch, an operation in progress).
#[derive(Clone, Debug, Default)]
pub struct Input {
    pub command: String,
    pub exit_code: Option<i32>,
    pub stderr: String,
    pub branch: Option<String>,
    pub in_progress: Option<String>,
}

pub fn request(i: &Input) -> Request {
    let code = i
        .exit_code
        .map(|c| c.to_string())
        .unwrap_or_else(|| "killed".into());
    Request {
        task: Task::ExplainError,
        input: super::compose(
            INSTRUCTIONS,
            &[
                ("command", &i.command),
                ("exit-code", &code),
                ("stderr", &i.stderr),
                ("branch", i.branch.as_deref().unwrap_or("")),
                ("in-progress", i.in_progress.as_deref().unwrap_or("")),
            ],
        ),
        schema: SCHEMA,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Explanation {
    pub explanation: String,
    pub steps: Vec<String>,
    /// Shown with a Copy button; never run by the app.
    pub command: Option<String>,
}

pub fn parse(v: &Value) -> Result<Explanation, AiError> {
    Ok(Explanation {
        explanation: super::str_field(v, "explanation")?.trim().to_string(),
        steps: super::str_list(v, "steps"),
        command: v
            .get("command")
            .and_then(Value::as_str)
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty()),
    })
}

impl Explanation {
    /// The explanation, the numbered steps and the command, as plain text.
    pub fn text(&self) -> String {
        let mut out = self.explanation.clone();
        for (i, s) in self.steps.iter().enumerate() {
            out.push_str(&format!("\n{}. {s}", i + 1));
        }
        if let Some(c) = &self.command {
            out.push_str(&format!("\n\n{c}"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_with_and_without_a_command() {
        let e = parse(
            &json!({"explanation": "Behind.", "steps": ["Pull", " "], "command": "git pull"}),
        )
        .unwrap();
        assert_eq!(e.steps, ["Pull"]);
        assert_eq!(e.command.as_deref(), Some("git pull"));
        assert_eq!(e.text(), "Behind.\n1. Pull\n\ngit pull");
        let e = parse(&json!({"explanation": "x", "steps": [], "command": ""})).unwrap();
        assert_eq!(e.command, None);
        assert!(parse(&json!({"steps": []})).is_err());
    }

    #[test]
    fn the_request_carries_stderr_and_state() {
        let r = request(&Input {
            command: "git push".into(),
            exit_code: Some(1),
            stderr: "rejected (non-fast-forward)".into(),
            branch: Some("main".into()),
            in_progress: None,
        });
        assert!(r.input.contains("<stderr>\nrejected"));
        assert!(r.input.contains("<branch>\nmain"));
        assert!(!r.input.contains("<in-progress>"));
    }
}
