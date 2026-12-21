//! Tests for the provider commands, against fake providers.

use super::issue::issue_with;
use super::*;

#[test]
fn a_comments_file_reads_lines_and_ranges() {
    let c = review_comments_arg(
        r#"[{"path":"a.rs","line":5,"start_line":3,"body":"x"},{"path":"b","line":2,"body":"y"}]"#,
    )
    .unwrap();
    assert_eq!((c[0].start_line, c[0].line), (3, 5));
    assert_eq!((c[1].start_line, c[1].line), (2, 2));
    assert!(review_comments_arg("{").is_err());
}
use crate::forge::github::Gh;
use crate::forge::github::fake::FakeGh;
use crate::git::CommandLog;
use crate::git::Wait as _;

const PRS: &str = include_str!("../../../forge/github/fixtures/pr_list.json");
const ISSUES: &str = include_str!("../../../forge/github/fixtures/issue_list.json");
const CHECKS: &str = include_str!("../../../forge/github/fixtures/pr_checks.json");
const VIEW: &str = include_str!("../../../forge/github/fixtures/pr_view.json");

fn gh(f: &FakeGh) -> Gh {
    Gh::new(&f.program, f.dir.path(), CommandLog::default(), "o/r")
}

#[test]
fn labels_people_closing_and_comment_edits_go_through_forge() {
    let f = FakeGh::new();
    let g = gh(&f);
    let labels = PrCmd::Labels {
        number: 4,
        add: vec!["bug".into()],
        remove: vec![],
    };
    let out = pr_with(&labels, &g, "me", None, false).wait().unwrap();
    assert_eq!(out.data["add"][0], "bug");
    let empty = IssueCmd::Assign {
        number: 4,
        add: vec![],
        remove: vec![],
    };
    assert!(
        issue_with(&empty, &g, false).wait().is_err(),
        "nothing to change"
    );
    let close = PrCmd::Close { number: 4 };
    let out = pr_with(&close, &g, "me", None, false).wait().unwrap();
    assert_eq!(out.data["state"], "CLOSED");
    let edit = IssueCmd::EditComment {
        number: 4,
        id: "99".into(),
        body: Some("better".into()),
        body_file: None,
    };
    issue_with(&edit, &g, false).wait().unwrap();
    let bad = PrCmd::EditComment {
        number: 4,
        id: "IC_node".into(),
        body: Some("x".into()),
        body_file: None,
    };
    assert!(pr_with(&bad, &g, "me", None, false).wait().is_err());
}

#[test]
fn run_jobs_logs_rerun_and_cancel_go_through_forge() {
    let f = FakeGh::new();
    f.answer(
        "run-view",
        include_str!("../../../forge/github/fixtures/run_jobs.json"),
    );
    let g = gh(&f);
    let out = run_with(&RunCmd::View { run: 9 }, &g, None, false)
        .wait()
        .unwrap();
    assert_eq!(out.data["jobs"][1]["state"], "fail");
    run_with(&RunCmd::Rerun { run: 9, all: true }, &g, None, false)
        .wait()
        .unwrap();
    run_with(&RunCmd::Cancel { run: 9 }, &g, None, false)
        .wait()
        .unwrap();
    let none = run_with(&RunCmd::List, &g, None, false).wait().unwrap();
    assert_eq!(none.data["runs"].as_array().unwrap().len(), 0);
}

#[test]
fn pr_list_view_and_checks_go_through_the_fake_gh() {
    let f = FakeGh::new();
    f.answer("pr-list", PRS);
    f.answer("pr-view", VIEW);
    f.answer("pr-checks", CHECKS);
    let g = gh(&f);
    let all = PrCmd::List {
        assigned: false,
        review_requested: false,
        all: true,
    };
    let out = pr_with(&all, &g, "someone", None, false).wait().unwrap();
    let n = out.data["pull_requests"].as_array().unwrap().len();
    assert!(n > 0, "{}", out.data);
    let mine = PrCmd::List {
        assigned: true,
        review_requested: false,
        all: false,
    };
    let out = pr_with(&mine, &g, "nobody-at-all", None, false)
        .wait()
        .unwrap();
    assert_eq!(out.data["pull_requests"].as_array().unwrap().len(), 0);
    let out = pr_with(&PrCmd::View { number: 1 }, &g, "x", None, false)
        .wait()
        .unwrap();
    assert!(out.data["title"].is_string());
    let out = pr_with(&PrCmd::Checks { number: 1 }, &g, "x", None, false)
        .wait()
        .unwrap();
    assert!(out.data["checks"].is_array());
    let calls = f.calls();
    assert!(
        calls
            .iter()
            .all(|c| c.contains("-R o/r") || c.contains("o/r")),
        "{calls:?}"
    );
}

#[test]
fn issues_list_view_comment_close_and_create() {
    let f = FakeGh::new();
    f.answer("issue-list", ISSUES);
    f.answer(
        "issue-view",
        include_str!("../../../forge/github/fixtures/issue_view.json"),
    );
    let g = gh(&f);
    let out = issue_with(
        &IssueCmd::List {
            closed: false,
            mine: false,
        },
        &g,
        false,
    )
    .wait()
    .unwrap();
    assert!(out.data["issues"][0]["number"].as_u64().is_some());
    let one = issue_with(&IssueCmd::View { number: 12 }, &g, false)
        .wait()
        .unwrap();
    assert_eq!(one.data["number"], 12);
    assert_eq!(one.data["state"], "OPEN");
    assert_eq!(one.data["assignees"][0], "ann");
    assert_eq!(one.data["comments"][0]["kind"], "comment");
    let comment = IssueCmd::Comment {
        number: 12,
        body: Some("Thanks".into()),
        body_file: None,
    };
    issue_with(&comment, &g, false).wait().unwrap();
    let closed = issue_with(&IssueCmd::Close { number: 12 }, &g, false)
        .wait()
        .unwrap();
    assert_eq!(closed.data["state"], "CLOSED");
    let empty = IssueCmd::Comment {
        number: 12,
        body: None,
        body_file: None,
    };
    let e = issue_with(&empty, &g, false).wait().err().unwrap();
    assert_eq!(e.exit, exit::USAGE);
    let create = IssueCmd::Create {
        title: "New".into(),
        body: None,
        body_file: None,
    };
    issue_with(&create, &g, false).wait().unwrap();
    let calls = f.calls();
    assert!(calls.iter().any(|c| c.starts_with("issue close 12")));
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("issue create -R o/r --title New"))
    );
}

#[test]
fn a_provider_without_the_issue_view_refuses_issue_changes_and_lists_for_view() {
    use crate::forge::Capabilities;
    use crate::forge::fake::FakeForge;
    let f = FakeForge::new(Capabilities {
        issue_view: false,
        ..Capabilities::ALL
    });
    let e = issue_with(&IssueCmd::Close { number: 1 }, &f, false)
        .wait()
        .err()
        .unwrap();
    assert_eq!(e.exit, exit::PRECONDITION);
    let e = issue_with(&IssueCmd::View { number: 999_999 }, &f, false)
        .wait()
        .err()
        .unwrap();
    assert_eq!(e.exit, exit::NOT_FOUND);
}

#[test]
fn line_comments_suggestions_and_reviews_go_through_forge() {
    use crate::forge::fake::FakeForge;
    use crate::forge::{Capabilities, ChangeRequestDetail, ReviewComment};
    let mut f = FakeForge::new(Capabilities::ALL);
    f.details.push(ChangeRequestDetail {
        number: 3,
        head_sha: "abc".into(),
        ..Default::default()
    });
    f.review_comments.push(ReviewComment {
        id: 1,
        path: "a.rs".into(),
        line: Some(2),
        body: "```suggestion\nx\n```".into(),
        ..Default::default()
    });
    let out = pr_with(&PrCmd::Comments { number: 3 }, &f, "me", None, false)
        .wait()
        .unwrap();
    assert_eq!(out.data["comments"][0]["suggestion"], "x");
    let line = PrCmd::Comment {
        number: 3,
        body: Some("y".into()),
        body_file: None,
        path: Some("a.rs".into()),
        line: Some(4),
        start_line: None,
        suggest: true,
    };
    let out = pr_with(&line, &f, "me", None, false).wait().unwrap();
    assert_eq!(out.data["start_line"], 4);
    let approve = PrCmd::Review {
        number: 3,
        approve: true,
        request_changes: false,
        body: None,
    };
    pr_with(&approve, &f, "me", None, false).wait().unwrap();
    let changes = PrCmd::Review {
        number: 3,
        approve: false,
        request_changes: true,
        body: None,
    };
    let e = pr_with(&changes, &f, "me", None, false)
        .wait()
        .err()
        .unwrap();
    assert_eq!(e.exit, exit::USAGE);
    assert!(f.calls().contains(&"line_comment 3 a.rs:4".to_string()));
    assert!(f.calls().contains(&"review 3".to_string()));
    // A provider without line comments says so plainly.
    let none = FakeForge::new(Capabilities {
        inline_comments: false,
        ..Capabilities::ALL
    });
    let e = pr_with(&line, &none, "me", None, false)
        .wait()
        .err()
        .unwrap();
    assert_eq!(e.exit, exit::PRECONDITION);
    // Answering a thread: found by id, refused without the capability.
    let reply = |id| PrCmd::Reply {
        number: 3,
        id,
        body: Some("ok".into()),
        body_file: None,
    };
    pr_with(&reply(1), &f, "me", None, false).wait().unwrap();
    assert!(f.calls().contains(&"reply 3 1".to_string()));
    let e = pr_with(&reply(9), &f, "me", None, false)
        .wait()
        .err()
        .unwrap();
    assert_eq!(e.exit, exit::NOT_FOUND);
    let no_replies = FakeForge::new(Capabilities {
        review_replies: false,
        ..Capabilities::ALL
    });
    let e = pr_with(&reply(1), &no_replies, "me", None, false)
        .wait()
        .err()
        .unwrap();
    assert_eq!(e.exit, exit::PRECONDITION);
}

#[test]
fn notifications_list_what_needs_you() {
    use crate::forge::fake::FakeForge;
    use crate::forge::{Capabilities, ChangeRequest, CheckState, ForgeUser};
    let mut f = FakeForge::new(Capabilities::ALL);
    f.change_requests.push(ChangeRequest {
        number: 8,
        author: ForgeUser::new("me"),
        checks_state: CheckState::Fail,
        ..Default::default()
    });
    let out = notifications_with(&NotificationsCmd::List, &f, "me")
        .wait()
        .unwrap();
    assert_eq!(out.data["notifications"][0]["kind"], "check_failed");
}

#[test]
fn a_dry_run_checkout_runs_nothing() {
    let f = FakeGh::new();
    let mut g = gh(&f);
    g.runner.dry_run = true;
    pr_with(&PrCmd::Checkout { number: 7 }, &g, "x", None, true)
        .wait()
        .unwrap();
    assert!(f.calls().is_empty());
    assert_eq!(g.runner.log.snapshot().len(), 1);
}

#[test]
fn pr_and_issue_commands_work_against_gitlab_through_forge() {
    use crate::forge::gitlab::{Gl, fake::FakeGlab};
    let f = FakeGlab::new();
    f.answer(
        "mr-list",
        include_str!("../../../forge/gitlab/fixtures/mr_list.json"),
    );
    f.answer(
        "issue-list",
        include_str!("../../../forge/gitlab/fixtures/issue_list.json"),
    );
    let g = Gl::new(
        &f.program,
        f.dir.path(),
        CommandLog::default(),
        None,
        "g/p",
        None,
    );
    let all = PrCmd::List {
        assigned: false,
        review_requested: false,
        all: true,
    };
    let out = pr_with(&all, &g, "me-reviewer", None, false)
        .wait()
        .unwrap();
    assert_eq!(out.data["pull_requests"].as_array().unwrap().len(), 2);
    let out = issue_with(
        &IssueCmd::List {
            closed: false,
            mine: false,
        },
        &g,
        false,
    )
    .wait()
    .unwrap();
    assert_eq!(out.data["issues"][0]["number"], 3);
    assert!(f.calls().iter().all(|c| c.contains("g/p")));
}
