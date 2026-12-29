//! What `codex exec --json` prints, and the answer schema in the form OpenAI takes. Pure.

use serde_json::{Map, Value, json};

use crate::ai::{AiError, ErrorKind};

/// One printed line that matters.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// The model's words; the last such line is the answer.
    Answer(String),
    /// It tried to use a tool, named.
    Tool(String),
    Failed(AiError),
}

pub fn parse_line(line: &str) -> Option<Line> {
    let v: Value = serde_json::from_str(line).ok()?;
    match v["type"].as_str()? {
        "item.started" | "item.updated" | "item.completed" => {
            let item = &v["item"];
            match item["type"].as_str().unwrap_or("unknown") {
                "agent_message" => {
                    let text = item["text"].as_str()?;
                    (v["type"] == "item.completed").then(|| Line::Answer(text.into()))
                }
                // Its thinking, and warnings about the run.
                "reasoning" | "error" => None,
                // Anything else is something it does: a kind that is new too.
                other => Some(Line::Tool(other.into())),
            }
        }
        "turn.failed" => Some(Line::Failed(failure(
            v["error"]["message"].as_str().unwrap_or_default(),
        ))),
        _ => None,
    }
}

/// The kind of failure in Codex's words: it gives no code of its own.
fn failure(message: &str) -> AiError {
    let m = message.to_ascii_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| m.contains(w));
    let kind = if any(&["401", "unauthorized", "log in again", "sign in again"]) {
        ErrorKind::SignedOut
    } else if any(&["402", "quota", "billing", "credits"]) {
        ErrorKind::Billing
    } else if any(&["429", "rate limit", "usage limit", "high demand"]) {
        ErrorKind::RateLimited
    } else {
        ErrorKind::Other
    };
    let first = message.lines().next().unwrap_or_default().trim();
    AiError::new(kind, format!("Codex stopped: {}", without_keys(first)))
}

/// `text` with each word that holds an OpenAI key, or part of one, replaced.
pub fn without_keys(text: &str) -> String {
    let word = |w: &str| match w.contains("sk-") {
        true => "(key)".to_string(),
        false => w.to_string(),
    };
    text.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

/// The answer's JSON, without the fields it left empty ([`schema`] makes it name them all).
pub fn answer(text: &str) -> Option<Value> {
    let mut v: Value = serde_json::from_str(text.trim()).ok()?;
    drop_nulls(&mut v);
    v.is_object().then_some(v)
}

fn drop_nulls(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.retain(|_, v| !v.is_null());
            o.values_mut().for_each(drop_nulls);
        }
        Value::Array(a) => a.iter_mut().for_each(drop_nulls),
        _ => {}
    }
}

/// A task's schema in the form Codex takes: it asks OpenAI for strict answers, where every field is
/// required, so one a task leaves optional may be null instead. Limits become words, as for the
/// hosted service; each task's `parse` still holds them.
pub fn schema(text: &str) -> Value {
    let mut v: Value = serde_json::from_str(text).unwrap_or_else(|_| json!({"type": "object"}));
    adapt(&mut v);
    v
}

fn adapt(v: &mut Value) {
    let Some(o) = v.as_object_mut() else { return };
    crate::ai::tasks::limits_as_words(o);
    if let Some(items) = o.get_mut("items") {
        adapt(items);
    }
    let required: Vec<String> = o
        .get("required")
        .and_then(Value::as_array)
        .map(|r| {
            r.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let Some(props) = o.get_mut("properties").and_then(Value::as_object_mut) else {
        return;
    };
    for (name, p) in props.iter_mut() {
        adapt(p);
        if !required.contains(name)
            && let Some(p) = p.as_object_mut()
        {
            nullable(p);
        }
    }
    let all: Vec<Value> = props.keys().map(|k| k.as_str().into()).collect();
    o.insert("required".into(), all.into());
}

fn nullable(p: &mut Map<String, Value>) {
    if let Some(t) = p.get("type").filter(|t| t.is_string()).cloned() {
        p.insert("type".into(), json!([t, "null"]));
    }
    if let Some(e) = p.get_mut("enum").and_then(Value::as_array_mut) {
        e.push(Value::Null);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::tasks;

    fn lines(text: &str) -> Vec<Line> {
        text.lines().filter_map(parse_line).collect()
    }

    #[test]
    fn a_good_run_gives_its_answer() {
        let l = lines(include_str!("fixtures/ok.jsonl"));
        let [Line::Answer(text)] = &l[..] else {
            panic!("{l:?}")
        };
        assert_eq!(answer(text).unwrap()["subject"], "Add search");
    }

    #[test]
    fn a_tool_of_any_kind_is_seen_before_the_answer() {
        let l = lines(include_str!("fixtures/tool.jsonl"));
        assert_eq!(l[0], Line::Tool("tool_call".into()));
        for kind in ["command_execution", "mcp_tool_call", "something_new"] {
            let line = format!(r#"{{"type":"item.started","item":{{"type":"{kind}"}}}}"#);
            assert_eq!(parse_line(&line), Some(Line::Tool(kind.into())));
        }
        let thinking = r#"{"type":"item.completed","item":{"type":"reasoning","text":"x"}}"#;
        assert_eq!(parse_line(thinking), None);
    }

    #[test]
    fn failures_have_a_kind() {
        for (text, kind) in [
            (
                include_str!("fixtures/error-401.jsonl"),
                ErrorKind::SignedOut,
            ),
            (include_str!("fixtures/error-402.jsonl"), ErrorKind::Billing),
            (
                include_str!("fixtures/error-429.jsonl"),
                ErrorKind::RateLimited,
            ),
            (
                include_str!("fixtures/error-500.jsonl"),
                ErrorKind::RateLimited,
            ),
        ] {
            let l = lines(text);
            assert!(
                matches!(&l[..], [Line::Failed(e)] if e.kind == kind),
                "{l:?}"
            );
        }
    }

    /// OpenAI refuses a strict schema with a field that is not required or an open object.
    fn strict(v: &Value) {
        for key in ["minimum", "maxItems", "maxLength"] {
            assert!(v.get(key).is_none(), "{v}");
        }
        if let Some(p) = v["properties"].as_object() {
            assert_eq!(v["additionalProperties"], false);
            let required = v["required"].as_array().unwrap();
            assert_eq!(required.len(), p.len(), "{v}");
            p.values().for_each(strict);
        }
        if v.get("items").is_some() {
            strict(&v["items"]);
        }
    }

    #[test]
    fn every_task_schema_is_strict_and_an_optional_field_may_be_null() {
        tasks::SCHEMAS.iter().for_each(|s| strict(&schema(s)));
        let v = schema(tasks::commit_message::SCHEMA);
        assert_eq!(v["properties"]["scope"]["type"], json!(["string", "null"]));
        assert_eq!(v["properties"]["subject"]["type"], "string");
        let a = answer(r#"{"subject":"s","body":"","scope":null}"#).unwrap();
        assert!(a.get("scope").is_none(), "as if it was left out");
        assert_eq!(answer("no json"), None);
    }
}
