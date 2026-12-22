//! The hosted service against a server on this computer, with a made-up key.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::json;

use super::anthropic::{self, SERVICE};
use super::*;
use crate::ai::{Backend, Task, tasks};
use crate::git::Wait as _;
use crate::test_server::{Reply, Request as Asked, Server};

const KEY: &str = "sk-made-up-key-1234";

fn sse(events: &[Value]) -> String {
    let one = |e: &Value| {
        let name = e["type"].as_str().unwrap();
        format!("event: {name}\ndata: {e}\n\n")
    };
    events.iter().map(one).collect()
}

/// A whole answer: `text` in pieces, with the events that carry nothing for the app.
fn answer(text: &str) -> String {
    let mut events = vec![
        json!({"type": "message_start", "message": {"model": "claude-opus-5-6",
            "usage": {"input_tokens": 1000, "output_tokens": 1}}}),
        json!({"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": ""}}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "signature_delta", "signature": "x"}}),
        json!({"type": "content_block_stop", "index": 0}),
        json!({"type": "ping"}),
        json!({"type": "something_new", "a": 1}),
        json!({"type": "content_block_start", "index": 1, "content_block": {"type": "text", "text": ""}}),
    ];
    let letters: Vec<char> = text.chars().collect();
    for piece in letters.chunks(7) {
        let piece: String = piece.iter().collect();
        events.push(json!({"type": "content_block_delta", "index": 1,
            "delta": {"type": "text_delta", "text": piece}}));
    }
    events.extend([
        json!({"type": "content_block_stop", "index": 1}),
        json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 500}}),
        json!({"type": "message_stop"}),
    ]);
    sse(&events)
}

fn hosted(profile: Profile) -> Hosted {
    let key = Secret::typed(KEY.into());
    Hosted::new(&SERVICE, profile, key, CommandLog::default())
}

fn to(server: &Server) -> Hosted {
    use_server(&server.url);
    hosted(Profile::default())
}

fn req(task: Task, schema: &'static str) -> Request {
    Request {
        task,
        input: "PRIVATE-DIFF".into(),
        schema,
    }
}

fn message() -> Request {
    req(Task::CommitMessage, tasks::commit_message::SCHEMA)
}

fn run(h: &Hosted, r: &Request) -> (Result<Outcome, AiError>, Vec<Event>) {
    let mut events = Vec::new();
    let cancel = Progress::default();
    let out = h.run(r, &mut |e| events.push(e), &cancel).wait();
    (out, events)
}

fn refusing(status: u16, body: Value) -> Server {
    Server::start(move |_| Reply::new(status, body.to_string()))
}

fn error_body(kind: &str) -> Value {
    json!({"type": "error", "request_id": "req_1",
        "error": {"type": kind, "message": format!("about {KEY} and PRIVATE-DIFF")}})
}

#[test]
fn a_message_streams_its_words_and_costs_what_it_used() {
    let text = json!({"subject": "Add \"x\"", "body": "Why:\né 😀"}).to_string();
    let server = Server::start(move |_| Reply::new(200, answer(&text)));
    let h = to(&server);
    let (out, events) = run(&h, &message());
    let out = out.unwrap();
    assert_eq!(out.json["subject"], "Add \"x\"");
    // 1000 in at $4 and 500 out at $20 a million.
    assert!((out.cost_usd.unwrap() - 0.014).abs() < 1e-9);
    let words: String = events
        .into_iter()
        .map(|e| match e {
            Event::Text(t) => t,
            e => panic!("{e:?}"),
        })
        .collect();
    assert_eq!(words, "Add \"x\"\n\nWhy:\né 😀");

    let asked = &server.seen()[0];
    assert_eq!(
        (asked.method.as_str(), asked.path.as_str()),
        ("POST", "/v1/messages")
    );
    assert_eq!(asked.header("x-api-key"), Some(KEY));
    assert_eq!(asked.header("anthropic-version"), Some(anthropic::VERSION));
    assert_eq!(asked.header("user-agent"), Some("git-eze"));
    let body: Value = serde_json::from_slice(&asked.body).unwrap();
    assert_eq!(body["model"], "claude-opus-5-6");
    assert_eq!(body["output_config"]["effort"], "medium");
    assert_eq!(body["fallbacks"], "default");
    assert!(!body.to_string().contains(KEY));

    // The log says it happened and how much went, not what.
    let log = h.log.snapshot();
    let entry = format!("{} {}", log[0].display, log[0].stderr);
    assert!(entry.contains("Anthropic POST") && entry.contains("[12 bytes]"));
    assert!(!entry.contains(KEY) && !entry.contains("PRIVATE"));
}

#[test]
fn errors_say_what_to_do_and_repeat_neither_key_nor_input() {
    for (status, kind, want) in [
        (401, "authentication_error", ErrorKind::KeyRefused),
        (403, "permission_error", ErrorKind::KeyRefused),
        (402, "billing_error", ErrorKind::Billing),
        (413, "request_too_large", ErrorKind::InputTooLarge),
        (400, "invalid_request_error", ErrorKind::Other),
        (429, "rate_limit_error", ErrorKind::RateLimited),
        (529, "overloaded_error", ErrorKind::RateLimited),
    ] {
        let server = refusing(status, error_body(kind));
        let h = to(&server);
        let e = run(&h, &message()).0.unwrap_err();
        assert_eq!(e.kind, want, "{status}");
        assert!(e.detail.contains("req_1"));
        let said = format!("{e:?} {e} {:?} {h:?}", h.log.snapshot(), h = h.key);
        assert!(!said.contains(KEY) && !said.contains("PRIVATE"), "{said}");
        // Only what passes by itself is asked again.
        let times = if status == 429 || status == 529 { 3 } else { 1 };
        assert_eq!(server.seen().len(), times, "{status}");
    }
}

#[test]
fn a_busy_service_is_asked_again_and_a_spent_limit_is_not() {
    let calls = AtomicUsize::new(0);
    let server = Server::start(move |_| match calls.fetch_add(1, Ordering::Relaxed) {
        0 => Reply::new(529, error_body("overloaded_error").to_string()),
        _ => Reply::new(200, answer(r#"{"subject":"a","body":""}"#)),
    });
    let (out, events) = run(&to(&server), &message());
    assert!(out.is_ok());
    let again = Event::Retrying {
        attempt: 1,
        kind: ErrorKind::RateLimited,
    };
    assert_eq!(events[0], again);

    let spent = json!({"error": {"type": "rate_limit_error",
        "details": {"error_code": "enforced_spend_limit_reached"}}});
    let server = refusing(429, spent);
    let e = run(&to(&server), &message()).0.unwrap_err();
    assert_eq!((e.kind, server.seen().len()), (ErrorKind::Billing, 1));

    // The service's own word, and a wait too long to sit through.
    for (name, value) in [("x-should-retry", "false"), ("retry-after", "600")] {
        let body = error_body("rate_limit_error").to_string();
        let server = Server::start(move |_| Reply::new(429, body.clone()).header(name, value));
        assert!(run(&to(&server), &message()).0.is_err());
        assert_eq!(server.seen().len(), 1, "{name}");
    }
}

#[test]
fn a_redirect_is_not_followed_so_the_key_reaches_no_other_host() {
    let other = Server::start(|_| Reply::new(200, "{}"));
    let elsewhere = format!("{}/v1/messages", other.url);
    let server = Server::start(move |_| Reply::new(307, "").header("location", &elsewhere));
    let h = to(&server);
    assert!(run(&h, &message()).0.is_err());
    assert!(h.check_key().wait().is_err());
    assert_eq!(server.seen().len(), 2);
    assert!(other.seen().is_empty());
}

#[test]
fn an_answer_that_is_not_whole_is_never_used() {
    let whole = answer(r#"{"subject":"a","body":""}"#);
    let cut = whole.split("event: message_delta").next().unwrap();
    let stopped = |why: &str| whole.replace("end_turn", why);
    let failed = format!("{cut}{}", sse(&[error_body("overloaded_error")]));
    // The type of the event is its own "error".
    let cases = [
        (cut.to_string(), ErrorKind::Other),
        (stopped("refusal"), ErrorKind::Refused),
        (stopped("max_tokens"), ErrorKind::NoStructuredOutput),
        (
            stopped("schema_enforcement_failed"),
            ErrorKind::NoStructuredOutput,
        ),
        (answer("not json"), ErrorKind::NoStructuredOutput),
        (failed, ErrorKind::RateLimited),
    ];
    for (body, want) in cases {
        let server = Server::start(move |_| Reply::new(200, body.clone()));
        let e = run(&to(&server), &message()).0.unwrap_err();
        assert_eq!(e.kind, want);
    }
}

#[test]
fn another_model_taking_over_is_read_and_charged_at_its_own_price() {
    let events = [
        json!({"type": "message_start", "message": {"model": "claude-opus-5-6", "usage": {"input_tokens": 1}}}),
        json!({"type": "content_block_start", "content_block": {"type": "text", "text": "{\"half"}}),
        json!({"type": "content_block_start", "content_block": {"type": "fallback",
            "from": {"model": "claude-opus-5-6"}, "to": {"model": "claude-opus-4-8"}}}),
        json!({"type": "content_block_start", "content_block": {"type": "text", "text": "{\"a\":1}"}}),
        json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"iterations": [
            {"type": "message", "model": "claude-opus-5-6", "input_tokens": 1_000_000, "output_tokens": 0},
            {"type": "fallback_message", "model": "claude-opus-4-8", "input_tokens": 1_000_000, "output_tokens": 0}
        ]}}),
        json!({"type": "message_stop"}),
    ];
    let mut r = anthropic::Reader::default();
    for line in sse(&events).lines() {
        r.line(line, Task::Review).unwrap();
    }
    assert_eq!(r.answer().unwrap(), json!({"a": 1}));
    assert_eq!(r.cost(), Some(9.0));
    assert_eq!(
        anthropic::price("claude-haiku-5-5", 100_001).unwrap().0,
        0.5
    );
    assert_eq!(anthropic::price("someone-elses", 1), None);
}

#[test]
fn cancel_and_the_time_limit_stop_a_call() {
    let cancel = Progress::default();
    let stop = cancel.clone();
    let server = Server::start(move |_| {
        stop.cancel();
        Reply::new(200, answer(r#"{"subject":"a","body":""}"#))
    });
    let e = to(&server)
        .run(&message(), &mut |_| {}, &cancel)
        .wait()
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Cancelled);

    let server = Server::start(|_| Reply {
        pause: Duration::from_secs(4),
        ..Reply::new(200, answer("{}"))
    });
    use_server(&server.url);
    let h = hosted(Profile {
        timeout_secs: 1,
        ..Profile::default()
    });
    assert_eq!(run(&h, &message()).0.unwrap_err().kind, ErrorKind::Timeout);
}

#[test]
fn an_answer_that_stops_says_whether_time_ran_out() {
    let kind = |e| broken_off(e).kind;
    let late = ureq::Error::Timeout(ureq::Timeout::Global).into_io();
    assert_eq!(kind(late), ErrorKind::Timeout);
    let gone = std::io::ErrorKind::UnexpectedEof.into();
    assert_eq!(kind(gone), ErrorKind::Other);
}

#[test]
fn a_request_over_the_cost_limit_is_not_sent() {
    let server = Server::start(|_| Reply::new(200, answer("{}")));
    let h = to(&server);
    let mut big = message();
    big.input = "x".repeat(400_000);
    let e = run(&h, &big).0.unwrap_err();
    assert_eq!(e.kind, ErrorKind::InputTooLarge);
    assert!(server.seen().is_empty());
    big.input.truncate(300_000);
    let most = h.output_limit(&big).unwrap();
    // $0.50 less about 100,500 tokens in at $4 a million leaves about 4,900 out at $20.
    assert!((4_000..5_000).contains(&most), "{most}");
}

#[test]
fn a_key_is_tried_before_it_is_kept() {
    let status = |s: u16| {
        let server = refusing(s, error_body("x"));
        let r = to(&server).check_key().wait();
        assert_eq!(server.seen()[0].path, "/v1/models?limit=1");
        r.map_err(|e| e.kind)
    };
    assert_eq!(status(200), Ok(()));
    assert_eq!(status(401), Err(ErrorKind::KeyRefused));
    assert_eq!(status(400), Err(ErrorKind::KeyScope));
    let line_break = Secret::typed("sk-made\r\nup: x".into());
    let h = Hosted::new(
        &SERVICE,
        Profile::default(),
        line_break,
        CommandLog::default(),
    );
    let e = h.check_key().wait().unwrap_err();
    assert_eq!(e.kind, ErrorKind::KeyRefused);
    assert!(!e.detail.contains("made"));
}

fn walk(v: &Value, seen: &mut impl FnMut(&Value)) {
    seen(v);
    match v {
        Value::Object(o) => o.values().for_each(|v| walk(v, seen)),
        Value::Array(a) => a.iter().for_each(|v| walk(v, seen)),
        _ => {}
    }
}

#[test]
fn every_task_schema_is_in_the_form_the_service_takes() {
    for text in tasks::SCHEMAS {
        let v = anthropic::schema(text);
        walk(&v, &mut |v| {
            for refused in ["minimum", "maximum", "minItems", "maxItems"] {
                assert!(v.get(refused).is_none(), "{refused} in {text}");
            }
            if v["type"] == "object" {
                assert_eq!(v["additionalProperties"], false, "{text}");
            }
            let items = &v["items"];
            if items["type"] == "object" {
                let props = items["properties"].as_object().unwrap();
                let (_, last) = props.iter().next_back().unwrap();
                assert!(last["type"] == "boolean" || last.get("enum").is_some());
            }
        });
    }
    let v = anthropic::schema(tasks::branch_name::SCHEMA);
    assert_eq!(v["properties"]["names"]["description"], "maxItems: 5");
}

/// Every task's answer comes back through `Ready`, read by the task's own parser.
#[test]
fn every_task_works_through_the_service() {
    use crate::ai::tasks::*;
    let answers = |asked: &Asked| {
        let body: Value = serde_json::from_slice(&asked.body).unwrap();
        let props = &body["output_config"]["format"]["schema"]["properties"];
        let (first, _) = props.as_object().unwrap().iter().next().unwrap();
        let a = match first.as_str() {
            "subject" => json!({"subject": "Add it", "body": ""}),
            "hunks" => json!({"hunks": [{"index": 0, "resolution": "a", "confidence": "high",
                "explanation": "", "item_end": true}]}),
            "explanation" => json!({"explanation": "Behind.", "steps": []}),
            "title" => json!({"title": "T", "body": ""}),
            "summary" => json!({"summary": "S", "points": []}),
            "sections" => json!({"sections": [{"title": "New", "items": ["x"], "item_end": true}]}),
            "names" => json!({"names": ["add-it"]}),
            "message" => json!({"message": "wip"}),
            "steps" => json!({"steps": []}),
            "findings" => json!({"findings": [{"path": "a", "severity": "low", "message": "m",
                "item_end": true}]}),
            "commits" => json!({"commits": [{"changes": [1], "subject": "Add it", "body": "",
                "item_end": true}]}),
            other => panic!("{other}"),
        };
        Reply::new(200, answer(&a.to_string()))
    };
    let server = Server::start(answers);
    let provider = Backend::Hosted(to(&server));
    let ask = |task, schema| {
        let (r, cancel) = (req(task, schema), Progress::default());
        provider.run(&r, &mut |_| {}, &cancel).wait().unwrap().json
    };
    commit_message::parse(&ask(Task::CommitMessage, commit_message::SCHEMA)).unwrap();
    conflict_hunks::parse(&ask(Task::ConflictHunks, conflict_hunks::SCHEMA), 1).unwrap();
    explain_error::parse(&ask(Task::ExplainError, explain_error::SCHEMA)).unwrap();
    pr_text::parse(&ask(Task::PrText, pr_text::SCHEMA)).unwrap();
    explain_diff::parse(&ask(Task::ExplainDiff, explain_diff::SCHEMA)).unwrap();
    range_summary::parse(&ask(Task::RangeSummary, range_summary::SCHEMA)).unwrap();
    stash_message::parse(&ask(Task::StashMessage, stash_message::SCHEMA)).unwrap();
    let names = ask(Task::BranchName, branch_name::SCHEMA);
    assert_eq!(names["names"][0], "add-it");
    rebase_plan::parse(&ask(Task::RebasePlan, rebase_plan::SCHEMA), &[]).unwrap();
    let found = review::parse(&ask(Task::Review, review::SCHEMA), &["a".into()]).unwrap();
    assert_eq!(found.len(), 1);
    let split = ask(Task::SplitCommits, split_commits::SCHEMA);
    assert_eq!(split_commits::parse(&split, &[vec![0]]).unwrap().len(), 1);
    assert_eq!(server.seen().len(), tasks::SCHEMAS.len());
}

#[test]
fn settings_choose_the_service_and_never_hold_the_key() {
    use crate::ai::hosted::key;
    let mut s = crate::app::settings::Settings::default();
    s.ai.add_service(&SERVICE, Some("claude-haiku-5-5"));
    s.ai.add_service(&SERVICE, None);
    assert_eq!(s.ai.profiles.len(), 2, "added once, beside Claude Code");
    let log = CommandLog::default();
    let ready = |s: &crate::app::settings::Settings| crate::ai::ready(s, None, &log).wait();
    let e = ready(&s).err().unwrap();
    assert_eq!(e.kind, ErrorKind::KeyMissing);
    key::save(&SERVICE, Secret::typed(KEY.into())).wait();
    let r = ready(&s).ok().unwrap();
    assert!(r.sign_in.bills_by_key());
    let Backend::Hosted(h) = &r.provider else {
        panic!("not the service")
    };
    assert_eq!(h.model(), "claude-haiku-5-5");
    assert!(!toml::to_string(&s).unwrap().contains(KEY));
    // One notice for each: this one says requests are charged.
    s.ai.mark_seen(ProviderKind::Claude);
    assert!(!s.ai.seen(ProviderKind::Anthropic));
    s.ai.mark_seen(ProviderKind::Anthropic);
    let back: crate::app::settings::Settings =
        toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
    assert!(back.ai.seen(ProviderKind::Anthropic));
    s.ai.remove_service(&SERVICE);
    assert_eq!(s.ai.default_choice().provider, ProviderKind::Claude);
}
