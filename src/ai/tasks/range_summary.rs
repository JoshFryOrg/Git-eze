//! Summarise a range / release notes (plan feature 6): the subjects and bodies of `A..B`, no
//! diffs, grouped into sections and copied as Markdown.

use serde_json::Value;

use crate::ai::{AiError, ErrorKind, Request, Task};

pub const SCHEMA: &str = r#"{"type":"object","properties":{"sections":{"type":"array","items":{"type":"object","properties":{"title":{"type":"string"},"items":{"type":"array","items":{"type":"string"}}},"required":["title","items"],"additionalProperties":false}}},"required":["sections"],"additionalProperties":false}"#;

pub const INSTRUCTIONS: &str = "Write release notes from the commits in <commits>. Group them \
into a few sections (for example Added, Changed, Fixed), each item one line a user understands. \
Leave out merges and changes with no visible effect.";

pub fn request(range: &str, commits: &str) -> Request {
    Request {
        task: Task::RangeSummary,
        input: super::compose(INSTRUCTIONS, &[("range", range), ("commits", commits)]),
        schema: SCHEMA,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub items: Vec<String>,
}

pub fn parse(v: &Value) -> Result<Vec<Section>, AiError> {
    let list = v.get("sections").and_then(Value::as_array).ok_or_else(|| {
        AiError::new(
            ErrorKind::NoStructuredOutput,
            "Claude's answer has no \"sections\".",
        )
    })?;
    Ok(list
        .iter()
        .filter_map(|s| {
            let title = s.get("title")?.as_str()?.trim().to_string();
            let items = super::str_list(s, "items");
            (!title.is_empty() && !items.is_empty()).then_some(Section { title, items })
        })
        .collect())
}

/// The sections as Markdown, for the clipboard.
pub fn markdown(sections: &[Section]) -> String {
    sections
        .iter()
        .map(|s| {
            let items: String = s.items.iter().map(|i| format!("- {i}\n")).collect();
            format!("## {}\n\n{items}", s.title)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_drops_empty_sections_and_renders_markdown() {
        let s = parse(&json!({"sections": [
            {"title": "Added", "items": ["Search"]},
            {"title": "Fixed", "items": []}
        ]}))
        .unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(markdown(&s), "## Added\n\n- Search\n");
        assert!(parse(&json!({})).is_err());
    }
}
