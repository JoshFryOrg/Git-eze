//! What a command prints: one JSON envelope with `--json`, short plain text otherwise. Progress,
//! `--log` lines and warnings go to stderr, so stdout is only the answer.
//!
//! The envelope (schema `git-eze.cli/1`):
//! `{"schema", "command", "ok": true, "data": {...}, "commands": [...]}` or
//! `{"schema", "command", "ok": false, "error": {"code", "message", "stderr"?, "hint"?}, "commands"}`.
//! Adding a field is compatible; renaming or removing one bumps the schema to `/2`.

use serde::Serialize;
use serde_json::Value;

use super::exit;

pub const SCHEMA: &str = "git-eze.cli/1";

/// A command's answer: the data for `--json` and the text for a person.
#[derive(Debug)]
pub struct Outcome {
    pub data: Value,
    pub human: String,
}

impl Outcome {
    pub fn new(data: Value, human: impl Into<String>) -> Self {
        Self {
            data,
            human: human.into(),
        }
    }
}

/// Why a command did not do what was asked (boxed: it travels in every `Result`).
#[derive(Debug, Clone)]
pub struct CliError(Box<ErrorInfo>);

impl std::ops::Deref for CliError {
    type Target = ErrorInfo;
    fn deref(&self) -> &ErrorInfo {
        &self.0
    }
}

impl std::ops::DerefMut for CliError {
    fn deref_mut(&mut self) -> &mut ErrorInfo {
        &mut self.0
    }
}

#[derive(Debug, Clone)]
pub struct ErrorInfo {
    /// The process exit code (`cli::exit`).
    pub exit: i32,
    /// A stable machine word (`not_a_repo`, `unknown_key`, `needs_confirm`...).
    pub code: &'static str,
    pub message: String,
    /// git's, gh's or josh's own words, when one of them refused.
    pub stderr: Option<String>,
    /// What to do next.
    pub hint: Option<String>,
    /// For a refused destructive command: what `--yes` would have done.
    pub data: Option<Value>,
}

impl CliError {
    pub fn new(exit: i32, code: &'static str, message: impl Into<String>) -> Self {
        Self(Box::new(ErrorInfo {
            exit,
            code,
            message: message.into(),
            stderr: None,
            hint: None,
            data: None,
        }))
    }

    pub fn usage(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(exit::USAGE, code, message)
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }

    /// A git error: a refusal keeps git's words; a missing program is `tool_missing`.
    pub fn git(e: crate::git::GitError) -> Self {
        use crate::git::GitError;
        match e {
            GitError::Spawn { program, source } => Self::new(
                exit::TOOL_MISSING,
                "tool_missing",
                format!("could not start {}: {source}", program.display()),
            )
            .hint("install it, or set its path with `git-eze-cli settings set git_path <path>`"),
            GitError::Failed {
                command, stderr, ..
            } => {
                let mut err = Self::new(exit::REFUSED, "refused", format!("`{command}` failed"));
                err.stderr = Some(stderr);
                err
            }
            other => Self::new(exit::REFUSED, "refused", other.to_string()),
        }
    }
}

/// One command git, gh or josh ran, as the envelope lists it.
#[derive(Serialize)]
pub struct Ran {
    pub command: String,
    pub exit: Option<i32>,
    pub ms: u128,
    /// Recorded by `--dry-run`, not run.
    pub dry_run: bool,
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: &'a str,
    message: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    stderr: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hint: Option<&'a str>,
}

#[derive(Serialize)]
struct Envelope<'a> {
    schema: &'a str,
    command: &'a str,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<ErrorBody<'a>>,
    commands: &'a [Ran],
}

/// The JSON text for a result.
pub fn envelope(command: &str, result: &Result<Outcome, CliError>, ran: &[Ran]) -> String {
    let env = match result {
        Ok(out) => Envelope {
            schema: SCHEMA,
            command,
            ok: true,
            data: Some(&out.data),
            error: None,
            commands: ran,
        },
        Err(e) => Envelope {
            schema: SCHEMA,
            command,
            ok: false,
            data: e.data.as_ref(),
            error: Some(ErrorBody {
                code: e.code,
                message: &e.message,
                stderr: e.stderr.as_deref(),
                hint: e.hint.as_deref(),
            }),
            commands: ran,
        },
    };
    serde_json::to_string_pretty(&env).unwrap_or_else(|_| "{}".into())
}

/// The plain text for an error, for stderr.
pub fn human_error(e: &CliError) -> String {
    let mut out = format!("error: {}", e.message);
    if let Some(stderr) = e.stderr.as_deref().filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("\n{}", stderr.trim_end()));
    }
    if let Some(hint) = &e.hint {
        out.push_str(&format!("\nhint: {hint}"));
    }
    out
}

/// A JSON value as one line of plain text: strings bare, everything else as JSON.
pub fn plain(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "(none)".into(),
        other => other.to_string(),
    }
}

/// `key = value` lines for every leaf of an object, nested keys dotted.
pub fn flatten(prefix: &str, v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(map) if !map.is_empty() => {
            for (k, v) in map {
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten(&key, v, out);
            }
        }
        other => out.push(format!("{prefix} = {}", plain(other))),
    }
}
