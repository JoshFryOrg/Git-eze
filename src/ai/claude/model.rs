//! Pure parsers for `claude auth status` and the `stream-json` lines of `claude -p`, tested on
//! the fixtures in `fixtures/`.

use serde_json::Value;

use crate::ai::{AiError, ErrorKind, Outcome, SignIn};

/// `claude auth status --json` into who is signed in. Unknown fields are ignored.
pub fn parse_status(out: &[u8]) -> Result<SignIn, AiError> {
    let v: Value = serde_json::from_slice(out).map_err(|e| {
        AiError::new(
            ErrorKind::Other,
            format!("could not read claude auth status: {e}"),
        )
    })?;
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    Ok(SignIn {
        logged_in: v.get("loggedIn").and_then(Value::as_bool).unwrap_or(false),
        email: s("email"),
        auth_method: s("authMethod").filter(|m| m != "none"),
        subscription: s("subscriptionType"),
    })
}

/// The `result` message that ends a run.
#[derive(Clone, Debug, PartialEq)]
pub struct RunResult {
    pub is_error: bool,
    pub subtype: String,
    /// The text answer, or the failure's text when `is_error`.
    pub result: Option<String>,
    pub structured: Option<Value>,
    pub cost_usd: Option<f64>,
    pub duration_ms: u64,
}

/// One line of `stream-json` that matters to the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// A text delta of the answer.
    Text(String),
    /// `system/api_retry`: an error category and the attempt.
    Retry {
        attempt: u32,
        kind: ErrorKind,
    },
    Result(RunResult),
}

/// Reads one `stream-json` line; `None` for lines the app does not use (init, assistant
/// messages, other events) and for anything that is not JSON.
pub fn parse_line(line: &str) -> Option<Line> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    match v.get("type")?.as_str()? {
        "stream_event" => {
            let d = v.get("event")?.get("delta")?;
            if d.get("type")?.as_str()? != "text_delta" {
                return None;
            }
            Some(Line::Text(d.get("text")?.as_str()?.to_string()))
        }
        "system" if v.get("subtype")?.as_str()? == "api_retry" => Some(Line::Retry {
            attempt: v.get("attempt").and_then(Value::as_u64).unwrap_or(0) as u32,
            kind: error_kind(v.get("error").and_then(Value::as_str).unwrap_or("")),
        }),
        "result" => Some(Line::Result(RunResult {
            is_error: v.get("is_error").and_then(Value::as_bool).unwrap_or(false),
            subtype: v
                .get("subtype")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            result: v.get("result").and_then(Value::as_str).map(str::to_string),
            structured: v.get("structured_output").cloned().filter(|s| !s.is_null()),
            cost_usd: v.get("total_cost_usd").and_then(Value::as_f64),
            duration_ms: v.get("duration_ms").and_then(Value::as_u64).unwrap_or(0),
        })),
        _ => None,
    }
}

/// A `system/api_retry` error category in the app's kinds.
pub fn error_kind(category: &str) -> ErrorKind {
    match category {
        "authentication_failed" | "oauth_org_not_allowed" => ErrorKind::SignedOut,
        "rate_limit" | "overloaded" => ErrorKind::RateLimited,
        "billing_error" | "account_on_hold" => ErrorKind::Billing,
        _ => ErrorKind::Other,
    }
}

/// A finished run's result as an answer or a plain error. The failure text Claude prints on
/// `is_error` is its own message (such as "Not logged in"), never the user's content.
pub fn outcome(r: &RunResult) -> Result<Outcome, AiError> {
    if r.is_error {
        let text = r.result.clone().unwrap_or_default();
        let lower = text.to_ascii_lowercase();
        let kind = if r.subtype == "error_max_budget_usd" {
            return Err(AiError::new(
                ErrorKind::Billing,
                "Stopped at this profile's cost limit.",
            ));
        } else if lower.contains("not logged in")
            || lower.contains("/login")
            || lower.contains("api key")
        {
            ErrorKind::SignedOut
        } else if lower.contains("credit balance") || lower.contains("billing") {
            ErrorKind::Billing
        } else if lower.contains("rate limit") || lower.contains("usage limit") {
            ErrorKind::RateLimited
        } else {
            ErrorKind::Refused
        };
        let detail = if text.is_empty() {
            format!("Claude stopped with an error ({}).", r.subtype)
        } else {
            text
        };
        return Err(AiError::new(kind, detail));
    }
    match &r.structured {
        Some(json) => Ok(Outcome {
            json: json.clone(),
            cost_usd: r.cost_usd,
            duration_ms: r.duration_ms,
        }),
        None => Err(AiError::new(
            ErrorKind::NoStructuredOutput,
            "Claude did not return a usable answer.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(fixture: &str) -> Vec<Line> {
        fixture.lines().filter_map(parse_line).collect()
    }

    fn result(fixture: &str) -> RunResult {
        lines(fixture)
            .into_iter()
            .find_map(|l| match l {
                Line::Result(r) => Some(r),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn status_signed_in_out_and_by_key() {
        let s = parse_status(include_bytes!("fixtures/auth-status-subscription.json")).unwrap();
        assert!(s.logged_in);
        assert_eq!(s.email.as_deref(), Some("someone@example.com"));
        assert_eq!(s.subscription.as_deref(), Some("team"));
        assert!(!s.bills_by_key());
        let s = parse_status(include_bytes!("fixtures/auth-status-signed-out.json")).unwrap();
        assert!(!s.logged_in);
        assert_eq!(s.auth_method, None);
        let s = parse_status(include_bytes!("fixtures/auth-status-api-key.json")).unwrap();
        assert!(s.bills_by_key());
        assert!(parse_status(b"not json").is_err());
    }

    #[test]
    fn ok_stream_gives_text_deltas_then_the_structured_answer() {
        let l = lines(include_str!("fixtures/stream-ok.jsonl"));
        assert_eq!(l[0], Line::Text("Add the ".into()));
        assert_eq!(l[1], Line::Text("parser".into()));
        assert_eq!(l.len(), 3, "init and assistant lines are skipped");
        let o = outcome(&result(include_str!("fixtures/stream-ok.jsonl"))).unwrap();
        assert_eq!(o.json["subject"], "Add the status parser");
        assert_eq!(o.cost_usd, Some(0.0123));
        assert_eq!(o.duration_ms, 1830);
    }

    #[test]
    fn captured_subscription_stream_returns_json_without_text_deltas() {
        // With --tools "" Claude still uses its internal StructuredOutput response tool.
        // Its input_json_delta chunks are not prose; only the final result is usable JSON.
        let fixture = include_str!("fixtures/stream-subscription.jsonl");
        let parsed = lines(fixture);
        assert_eq!(
            parsed.len(),
            1,
            "protocol and JSON argument deltas are skipped"
        );
        assert!(matches!(parsed[0], Line::Result(_)));
        let r = result(fixture);
        assert!(!r.is_error);
        assert_eq!(r.subtype, "success");
        let o = outcome(&r).unwrap();
        assert_eq!(o.json, serde_json::json!({"answer": "ok"}));
        assert_eq!(o.cost_usd, Some(0.010532));
        assert_eq!(o.duration_ms, 1561);
    }

    #[test]
    fn is_error_is_checked_not_only_the_exit_code() {
        let e = outcome(&result(include_str!("fixtures/stream-is-error.jsonl"))).unwrap_err();
        assert_eq!(e.kind, ErrorKind::SignedOut);
    }

    #[test]
    fn a_missing_structured_output_is_its_own_error() {
        let e = outcome(&result(include_str!("fixtures/stream-no-structured.jsonl"))).unwrap_err();
        assert_eq!(e.kind, ErrorKind::NoStructuredOutput);
    }

    #[test]
    fn retry_events_and_budget_stop() {
        let l = lines(include_str!("fixtures/stream-retry.jsonl"));
        assert_eq!(
            l[0],
            Line::Retry {
                attempt: 1,
                kind: ErrorKind::RateLimited
            }
        );
        assert!(outcome(&result(include_str!("fixtures/stream-retry.jsonl"))).is_ok());
        let e = outcome(&result(include_str!("fixtures/stream-budget.jsonl"))).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Billing);
    }

    #[test]
    fn junk_lines_are_skipped() {
        assert_eq!(parse_line(""), None);
        assert_eq!(parse_line("Waiting for background work"), None);
        assert_eq!(parse_line("{\"type\":\"user\"}"), None);
    }
}
