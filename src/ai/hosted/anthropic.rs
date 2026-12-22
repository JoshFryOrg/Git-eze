//! Anthropic's Messages API, the pure parts: the request body, the schema it accepts, the event
//! stream, what a call cost and what an error means. Checked against platform.claude.com on
//! 2026-12-22; nothing here reaches the network.

use serde_json::{Map, Value, json};

use super::{Model, Service};
use crate::ai::{AiError, ErrorKind, ProviderKind, Request, Task};

pub const VERSION: &str = "2026-10-21";
/// Lets another of the service's models answer when the first one's safety check declines.
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

pub static SERVICE: Service = Service {
    kind: ProviderKind::Anthropic,
    company: "Anthropic",
    base: "https://api.anthropic.com",
    key_page: "https://platform.claude.com/keys/api-keys",
    models: &[
        model("claude-opus-5-6", "Claude Opus 5.6", 4.0, 20.0, true),
        model("claude-sonnet-5-6", "Claude Sonnet 5.6", 2.0, 10.0, true),
        model("claude-haiku-5-5", "Claude Haiku 5.5", 0.1, 0.5, false),
    ],
};

/// Prices of models only ever reached as a stand-in for a declined request.
const STAND_INS: &[Model] = &[
    model("claude-opus-5-5", "", 4.0, 20.0, true),
    model("claude-opus-5", "", 5.0, 25.0, true),
    model("claude-opus-4-8", "", 5.0, 25.0, false),
    model("claude-sonnet-5-5", "", 2.0, 10.0, true),
    model("claude-sonnet-5", "", 2.0, 10.0, false),
];

const fn model(
    id: &'static str,
    name: &'static str,
    input: f64,
    output: f64,
    stand_in: bool,
) -> Model {
    Model {
        id,
        name,
        input,
        output,
        stand_in,
    }
}

/// Claude Haiku 5.5 costs five times as much for a prompt over this many tokens.
const HAIKU: &str = "claude-haiku-5-5";
const HAIKU_LONG: u64 = 100_000;

/// Dollars per million tokens in and out, for a prompt of `input` tokens.
pub fn price(id: &str, input: u64) -> Option<(f64, f64)> {
    let m = SERVICE
        .models
        .iter()
        .chain(STAND_INS)
        .find(|m| m.id == id)?;
    let times = if id == HAIKU && input > HAIKU_LONG {
        5.0
    } else {
        1.0
    };
    Some((m.input * times, m.output * times))
}

/// The request body. Thinking and sampling are left at the model's own settings.
pub fn body(req: &Request, model: &str, effort: &str, max_tokens: u64) -> Value {
    let mut b = json!({
        "model": model,
        "max_tokens": max_tokens,
        "stream": true,
        "system": crate::ai::claude::args::SYSTEM_PROMPT,
        "messages": [{"role": "user", "content": req.input}],
        "output_config": {
            "effort": effort,
            "format": {"type": "json_schema", "schema": schema(req.schema)},
        },
    });
    if stands_in(model) {
        b["fallbacks"] = json!("default");
    }
    b
}

/// Whether the service can answer with another model when `model` declines.
pub fn stands_in(model: &str) -> bool {
    SERVICE.models.iter().any(|m| m.id == model && m.stand_in)
}

/// A task's schema in the form the service takes. It refuses number and list limits, so those
/// become words; and a list can end early when each item ends in free text, so such an item gets
/// a short last field (the parsers read fields by name and ignore it).
pub fn schema(text: &str) -> Value {
    let mut v: Value = serde_json::from_str(text).unwrap_or_else(|_| json!({"type": "object"}));
    adapt(&mut v, false);
    v
}

const LAST: &str = "item_end";

fn adapt(v: &mut Value, in_list: bool) {
    let Some(o) = v.as_object_mut() else { return };
    let mut limits = Vec::new();
    for key in ["minimum", "maximum", "minItems", "maxItems", "maxLength"] {
        if let Some(n) = o.shift_remove(key) {
            limits.push(format!("{key}: {n}"));
        }
    }
    if !limits.is_empty() {
        o.insert("description".into(), limits.join(", ").into());
    }
    if let Some(items) = o.get_mut("items") {
        adapt(items, true);
    }
    let Some(props) = o.get_mut("properties").and_then(Value::as_object_mut) else {
        return;
    };
    props.values_mut().for_each(|p| adapt(p, false));
    if !in_list {
        return;
    }
    let Some(free) = ends_in_free_text(props) else {
        return;
    };
    props.insert(LAST.into(), json!({"type": "boolean"}));
    if let Some(required) = o.get_mut("required").and_then(Value::as_array_mut) {
        for name in [free.as_str(), LAST] {
            if !required.iter().any(|r| r == name) {
                required.push(name.into());
            }
        }
    }
}

fn ends_in_free_text(props: &Map<String, Value>) -> Option<String> {
    let (name, last) = props.iter().next_back()?;
    let free = last["type"] == "array" || last["type"] == "string" && last.get("enum").is_none();
    free.then(|| name.clone())
}

/// The answer as its events arrive.
#[derive(Default)]
pub struct Reader {
    model: String,
    /// The last text block: the JSON. An earlier one was cut off when another model took over.
    text: String,
    texts: usize,
    /// How much of the readable text was handed on.
    shown: String,
    stop: Option<String>,
    usage: Map<String, Value>,
    done: bool,
}

impl Reader {
    /// Reads one line of the stream. For a commit message, gives the words that are new since
    /// the last call.
    pub fn line(&mut self, line: &str, task: Task) -> Result<Option<String>, AiError> {
        // The event's name is repeated inside its data; comments and blank lines say nothing.
        let Some(data) = line.strip_prefix("data:") else {
            return Ok(None);
        };
        let Ok(v) = serde_json::from_str::<Value>(data.trim()) else {
            return Err(super::cut_off());
        };
        match v["type"].as_str().unwrap_or_default() {
            "message_start" => {
                self.model = text_of(&v["message"]["model"]);
                self.add_usage(&v["message"]["usage"]);
            }
            "content_block_start" => match v["content_block"]["type"].as_str() {
                Some("text") => {
                    self.text = text_of(&v["content_block"]["text"]);
                    self.texts += 1;
                }
                Some("fallback") => self.model = text_of(&v["content_block"]["to"]["model"]),
                _ => {}
            },
            "content_block_delta" if v["delta"]["type"] == "text_delta" => {
                self.text
                    .push_str(v["delta"]["text"].as_str().unwrap_or_default());
                if task == Task::CommitMessage && self.texts == 1 {
                    return Ok(self.news());
                }
            }
            "message_delta" => {
                if let Some(s) = v["delta"]["stop_reason"].as_str() {
                    self.stop = Some(s.to_string());
                }
                self.add_usage(&v["usage"]);
            }
            "message_stop" => self.done = true,
            // Sent after the answer began, so there is no status to go by.
            "error" => return Err(failure(None, &v)),
            _ => {}
        }
        Ok(None)
    }

    pub fn done(&self) -> bool {
        self.done
    }

    /// Later counts replace earlier ones: they are running totals.
    fn add_usage(&mut self, u: &Value) {
        for (k, v) in u.as_object().into_iter().flatten() {
            if !v.is_null() {
                self.usage.insert(k.clone(), v.clone());
            }
        }
    }

    fn news(&mut self) -> Option<String> {
        let now = readable(&self.text);
        let new = now.strip_prefix(self.shown.as_str())?.to_string();
        self.shown = now;
        (!new.is_empty()).then_some(new)
    }

    /// What the call cost; `None` when a model without a known price took part.
    pub fn cost(&self) -> Option<f64> {
        let whole = Value::Object(self.usage.clone());
        // Each model that took part is charged for its own share.
        match whole["iterations"].as_array().filter(|i| !i.is_empty()) {
            Some(parts) => parts
                .iter()
                .map(|p| cost_of(p["model"].as_str().unwrap_or(&self.model), p))
                .sum(),
            None => cost_of(&self.model, &whole),
        }
    }

    /// The finished answer's JSON.
    pub fn answer(&self) -> Result<Value, AiError> {
        let no = |why: &str| Err(AiError::new(ErrorKind::NoStructuredOutput, why));
        if !self.done {
            return Err(super::cut_off());
        }
        match self.stop.as_deref() {
            Some("end_turn") => serde_json::from_str(&self.text)
                .or_else(|_| no("Claude did not return a usable answer.")),
            Some("refusal") => Err(AiError::new(
                ErrorKind::Refused,
                "Claude declined this request.",
            )),
            Some("max_tokens" | "model_context_window_exceeded") => {
                no("Claude's answer was cut off before it was complete.")
            }
            _ => no("Claude did not return a usable answer."),
        }
    }
}

fn cost_of(model: &str, u: &Value) -> Option<f64> {
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    // The app never asks for caching, so these are zero unless the service changes its ways.
    let input = n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens");
    let (i, o) = price(model, input)?;
    Some((input as f64 * i + n("output_tokens") as f64 * o) / 1e6)
}

fn text_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// The words of a commit message inside JSON that is still arriving.
pub fn readable(json: &str) -> String {
    let field = |name: &str| {
        let after = json.split_once(&format!("\"{name}\""))?.1.trim_start();
        let raw = after.strip_prefix(':')?.trim_start().strip_prefix('"')?;
        let mut escaped = false;
        let end = raw.char_indices().find(|&(_, c)| {
            let ends = c == '"' && !escaped;
            escaped = c == '\\' && !escaped;
            ends
        });
        let mut raw = &raw[..end.map_or(raw.len(), |(i, _)| i)];
        // An escape cut in half (`\u00`, or half of a pair) waits for its rest.
        loop {
            if let Ok(s) = serde_json::from_str::<String>(&format!("\"{raw}\"")) {
                return Some(s);
            }
            raw = &raw[..raw.rfind('\\')?];
        }
    };
    let subject = field("subject").unwrap_or_default();
    match field("body").filter(|b| !b.is_empty()) {
        Some(b) => format!("{subject}\n\n{b}"),
        None => subject,
    }
}

/// An error answer. Its own message is never repeated: it could quote what was sent. Only its
/// kind and the number support asks for are.
pub fn failure(status: Option<u16>, body: &Value) -> AiError {
    let e = &body["error"];
    let kind = e["type"].as_str().unwrap_or_default();
    let code = e["details"]["error_code"].as_str().unwrap_or_default();
    let spent = code == "enforced_spend_limit_reached";
    let k = match (status, kind) {
        _ if spent => ErrorKind::Billing,
        (Some(402), _) | (_, "billing_error") => ErrorKind::Billing,
        (Some(401 | 403), _) | (_, "authentication_error" | "permission_error") => {
            ErrorKind::KeyRefused
        }
        (Some(413), _) | (_, "request_too_large") => ErrorKind::InputTooLarge,
        (Some(429 | 529), _) | (_, "rate_limit_error" | "overloaded_error") => {
            ErrorKind::RateLimited
        }
        (Some(504), _) | (_, "timeout_error") => ErrorKind::Timeout,
        _ => ErrorKind::Other,
    };
    let word = |s: &str| {
        let ok = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        (!s.is_empty() && s.len() <= 64 && s.bytes().all(ok)).then(|| s.to_string())
    };
    let mut parts: Vec<String> = status.map(|s| s.to_string()).into_iter().collect();
    parts.extend([kind, code].into_iter().filter_map(word));
    parts.extend(body["request_id"].as_str().and_then(word));
    let detail = if parts.is_empty() {
        "Anthropic refused the request.".to_string()
    } else {
        format!("Anthropic refused the request ({}).", parts.join(", "))
    };
    AiError::new(k, detail)
}

/// Whether the same request may be sent again: the service's own word first, else the kinds
/// that pass by themselves.
pub fn may_retry(status: u16, says: Option<&str>, kind: &ErrorKind) -> bool {
    if *kind == ErrorKind::Billing {
        return false;
    }
    match says {
        Some("true") => true,
        Some("false") => false,
        _ => matches!(status, 408 | 409 | 429) || status >= 500,
    }
}
