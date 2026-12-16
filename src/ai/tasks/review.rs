//! Review before commit (plan feature 10): the staged, filtered diff, read for likely mistakes.
//! Off unless asked; findings are listed, never applied.

use serde_json::Value;

use crate::ai::{AiError, ErrorKind, Request, Task};

pub const SCHEMA: &str = r#"{"type":"object","properties":{"findings":{"type":"array","items":{"type":"object","properties":{"path":{"type":"string"},"line":{"type":"integer"},"severity":{"type":"string","enum":["high","medium","low"]},"message":{"type":"string"}},"required":["path","severity","message"],"additionalProperties":false}}},"required":["findings"],"additionalProperties":false}"#;

pub const INSTRUCTIONS: &str = "Review the staged changes in <diff> before they are committed. \
List only real problems: bugs, mistakes, leftover debugging, security issues, and clear \
inconsistencies; no style preferences. Give the file path, the line in the new file when you \
can, a severity, and one or two sentences. Return an empty list when nothing is wrong.";

pub fn request(diff: &str) -> Request {
    Request {
        task: Task::Review,
        input: super::compose(INSTRUCTIONS, &[("diff", diff)]),
        schema: SCHEMA,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Finding {
    pub path: String,
    pub line: Option<u64>,
    pub severity: String,
    pub message: String,
}

/// Findings, most severe first; ones naming a file that was not sent are dropped.
pub fn parse(v: &Value, sent: &[String]) -> Result<Vec<Finding>, AiError> {
    let list = v.get("findings").and_then(Value::as_array).ok_or_else(|| {
        AiError::new(
            ErrorKind::NoStructuredOutput,
            "Claude's answer has no \"findings\".",
        )
    })?;
    let rank = |s: &str| match s {
        "high" => 0,
        "medium" => 1,
        _ => 2,
    };
    let mut out: Vec<Finding> = list
        .iter()
        .filter_map(|f| {
            let path = f.get("path")?.as_str()?.trim().to_string();
            if !sent.contains(&path) {
                return None;
            }
            Some(Finding {
                path,
                line: f.get("line").and_then(Value::as_u64),
                severity: f.get("severity")?.as_str()?.to_string(),
                message: f.get("message")?.as_str()?.trim().to_string(),
            })
        })
        .collect();
    out.sort_by_key(|f| rank(&f.severity));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn findings_sorted_and_unknown_files_dropped() {
        let v = json!({"findings": [
            {"path": "a.rs", "severity": "low", "message": "x"},
            {"path": "b.rs", "line": 3, "severity": "high", "message": "y"},
            {"path": "nope.rs", "severity": "high", "message": "z"}
        ]});
        let f = parse(&v, &["a.rs".into(), "b.rs".into()]).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].path, "b.rs");
        assert_eq!(f[0].line, Some(3));
        assert!(parse(&json!({}), &[]).is_err());
    }
}
