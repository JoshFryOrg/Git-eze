//! One module per feature: its instructions (a `const`), its JSON Schema (a `const`), how its
//! input is gathered, and a pure `parse` of the answer. The instructions and the data travel
//! together on stdin ([`compose`]).

pub mod branch_name;
pub mod commit_message;
pub mod conflict_hunks;
pub mod explain_diff;
pub mod explain_error;
pub mod pr_text;
pub mod range_summary;
pub mod rebase_plan;
pub mod review;
pub mod split_commits;
pub mod stash_message;

/// Every task's schema (a test checks each is one line of valid JSON).
pub const SCHEMAS: &[&str] = &[
    commit_message::SCHEMA,
    conflict_hunks::SCHEMA,
    explain_error::SCHEMA,
    pr_text::SCHEMA,
    explain_diff::SCHEMA,
    range_summary::SCHEMA,
    branch_name::SCHEMA,
    stash_message::SCHEMA,
    rebase_plan::SCHEMA,
    review::SCHEMA,
    split_commits::SCHEMA,
];

use serde_json::Value;

use crate::ai::{AiError, ErrorKind};

/// The text sent on stdin: the task's instructions, then each data section in its own block.
pub fn compose(instructions: &str, sections: &[(&str, &str)]) -> String {
    let mut s = String::from(instructions.trim());
    s.push_str("\n\n");
    for (name, body) in sections {
        if body.trim().is_empty() {
            continue;
        }
        s.push_str(&format!("<{name}>\n{}\n</{name}>\n\n", body.trim_end()));
    }
    s
}

/// Takes the number and length limits out of a schema's object and says them in its description:
/// not every service takes them. Each task's `parse` holds them whatever the answer.
pub(crate) fn limits_as_words(o: &mut serde_json::Map<String, Value>) {
    let mut limits = Vec::new();
    for key in ["minimum", "maximum", "minItems", "maxItems", "maxLength"] {
        if let Some(n) = o.shift_remove(key) {
            limits.push(format!("{key}: {n}"));
        }
    }
    if !limits.is_empty() {
        o.insert("description".into(), limits.join(", ").into());
    }
}

/// A required string field.
pub(crate) fn str_field<'a>(v: &'a Value, key: &str) -> Result<&'a str, AiError> {
    v.get(key).and_then(Value::as_str).ok_or_else(|| {
        AiError::new(
            ErrorKind::NoStructuredOutput,
            format!("The answer has no \"{key}\"."),
        )
    })
}

/// An optional list of strings (missing is empty), each trimmed, empty ones dropped.
pub(crate) fn str_list(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn compose_skips_empty_sections() {
        let t = super::compose("Do it.", &[("diff", "+a\n"), ("draft", "  ")]);
        assert_eq!(t, "Do it.\n\n<diff>\n+a\n</diff>\n\n");
    }

    #[test]
    fn every_schema_is_valid_json() {
        for s in super::SCHEMAS {
            let v: serde_json::Value = serde_json::from_str(s).unwrap();
            assert_eq!(v["type"], "object");
            assert!(!s.contains('\n'), "one line for argv");
        }
    }
}
