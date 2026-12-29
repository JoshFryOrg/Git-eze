//! Fixture tests for the `gh --json` parsers.

use super::*;

#[test]
fn merge_methods_follow_the_repository() {
    let m = parse_merge_methods(
        br#"{"mergeCommitAllowed":false,"squashMergeAllowed":true,"rebaseMergeAllowed":false}"#,
    )
    .unwrap();
    assert_eq!(m, [t::MergeMethod::Squash]);
    assert_eq!(parse_merge_methods(b"{}").unwrap().len(), 3);
}

#[test]
fn run_jobs_and_logs_read() {
    let j = parse_run_jobs(include_bytes!("../fixtures/run_jobs.json")).unwrap();
    assert_eq!(j.len(), 2);
    assert_eq!((j[0].id, j[0].state), (101, CheckState::Pass));
    assert_eq!(j[1].state, CheckState::Fail);
    let log = job_log_text(b"build\tRun tests\t2026-12-18T10:00:00.0Z test a ... FAILED\nplain");
    assert_eq!(log, "Run tests | test a ... FAILED\nplain");
    assert!(parse_run_jobs(b"nope").is_err());
}

#[test]
fn labels_logins_and_comment_ids_read() {
    let l = parse_labels(br##"[{"name":"bug","color":"d73a4a"},{"name":"x","color":"#00ff00"}]"##)
        .unwrap();
    assert_eq!(l[0].color, "d73a4a");
    assert_eq!(l[1].color, "00ff00");
    assert_eq!(parse_logins(b"ann\n\nbob\n").len(), 2);
    assert_eq!(
        comment_id("https://github.com/o/r/pull/1#issuecomment-99"),
        "99"
    );
    assert_eq!(comment_id("https://github.com/o/r/pull/1"), "");
    assert_eq!(comment_id("x#issuecomment-1a"), "");
    let d = parse_pr_view(br#"{"assignees":[{"login":"ann"}]}"#).unwrap();
    assert_eq!(t::ChangeRequestDetail::from(d).assignees[0].login, "ann");
}

#[test]
fn a_review_is_one_json_with_every_comment() {
    let r = crate::forge::NewReview {
        verdict: Some(t::ReviewKind::RequestChanges),
        body: "Looks good".into(),
        commit: "abc".into(),
        comments: vec![
            crate::forge::NewReviewComment {
                path: "a.rs".into(),
                start_line: 3,
                line: 5,
                body: "range".into(),
                commit: "abc".into(),
            },
            crate::forge::NewReviewComment {
                path: "b.rs".into(),
                start_line: 7,
                line: 7,
                body: "one".into(),
                commit: "abc".into(),
            },
        ],
    };
    let v: serde_json::Value = serde_json::from_str(&review_json(&r)).unwrap();
    assert_eq!(v["event"], "REQUEST_CHANGES");
    assert_eq!(v["commit_id"], "abc");
    assert_eq!(v["comments"][0]["start_line"], 3);
    assert_eq!(v["comments"][0]["line"], 5);
    assert!(v["comments"][1].get("start_line").is_none());
    let plain = crate::forge::NewReview::default();
    assert!(review_json(&plain).contains("\"COMMENT\""));
}

const PR_LIST: &str = include_str!("../fixtures/pr_list.json");
const PR_VIEW: &str = include_str!("../fixtures/pr_view.json");
const PR_CHECKS: &str = include_str!("../fixtures/pr_checks.json");
const RUN_LIST: &str = include_str!("../fixtures/run_list.json");
const ISSUE_LIST: &str = include_str!("../fixtures/issue_list.json");

#[test]
fn pr_list_reads_states_drafts_forks_and_checks() {
    let prs = parse_pr_list(PR_LIST.as_bytes()).unwrap();
    assert_eq!(prs.len(), 4);
    let bot = &prs[0];
    assert_eq!(bot.number, 15341);
    assert_eq!(bot.author.login, "app/dependabot");
    assert_eq!(bot.review_decision, "REVIEW_REQUIRED");
    // Skipped, success and a passing commit status: a pass.
    assert_eq!(bot.checks(), CheckState::Pass);
    assert_eq!(bot.local_branch(), Some(bot.head_ref_name.as_str()));
    assert_eq!(bot.review_requests[0].who(), "cli");

    let draft = &prs[1];
    assert!(draft.is_draft);
    assert_eq!(draft.checks(), CheckState::None, "no checks at all");
    assert!(draft.wants_review_from("Me-Reviewer"));
    assert!(
        !bot.wants_review_from("me-reviewer"),
        "a team is not matched"
    );

    let fork = &prs[2];
    assert!(fork.is_cross_repository);
    assert_eq!(fork.local_branch(), None, "a fork's `trunk` is not ours");
    assert_eq!(
        fork.checks(),
        CheckState::Fail,
        "a failure beats a run in progress"
    );

    assert_eq!(prs[3].checks(), CheckState::Pending);
}

#[test]
fn converts_into_the_neutral_types() {
    let prs: Vec<t::ChangeRequest> = neutral(parse_pr_list(PR_LIST.as_bytes()).unwrap());
    assert_eq!(prs[2].local_branch(), None);
    assert_eq!(prs[2].checks(), CheckState::Fail);
    assert_eq!(prs[0].review_requests[0].who(), "cli");
    let d: t::ChangeRequestDetail = parse_pr_view(PR_VIEW.as_bytes()).unwrap().into();
    assert!(!d.head_sha.is_empty() && !d.commits.is_empty());
    let r = parse_releases(
        br#"[{"tagName":"v1.2.0","name":"One two","isDraft":false,"isPrerelease":true,"publishedAt":"2026-12-01T00:00:00Z"}]"#,
        "o/r",
    )
    .unwrap();
    assert_eq!(r[0].url, "https://github.com/o/r/releases/tag/v1.2.0");
    assert!(r[0].prerelease);
}

#[test]
fn empty_output_is_an_empty_list() {
    assert!(parse_pr_list(b"").unwrap().is_empty());
    assert!(parse_pr_list(b"[]\n").unwrap().is_empty());
    assert!(parse_issues(b"  ").unwrap().is_empty());
    assert!(parse_checks(b"").unwrap().is_empty());
    assert!(parse_pr_list(b"not json").is_err());
}

#[test]
fn pr_view_reads_reviews_commits_and_files() {
    let pr = parse_pr_view(PR_VIEW.as_bytes()).unwrap();
    assert_eq!(pr.number, 15330);
    assert!(pr.is_draft);
    assert!(pr.body.contains("Closes #12"));
    assert_eq!(pr.labels[0].name, "enhancement");
    assert_eq!(pr.commits[0].message_headline, "Add a thing");
    assert_eq!(pr.commits[0].authors[0].login, "octo-dev");
    assert_eq!(pr.files[1].path, "docs/b c.md");
    assert_eq!(pr.files[0].additions, 10);
    assert_eq!(pr.latest_reviews[1].state, "CHANGES_REQUESTED");
    let who: Vec<&str> = pr.review_requests.iter().map(|r| r.who()).collect();
    assert_eq!(who, ["carol", "Core"]);
    assert_eq!(pr.base_ref_oid.len(), 40);
}

#[test]
fn checks_buckets() {
    let checks = parse_checks(PR_CHECKS.as_bytes()).unwrap();
    let states: Vec<CheckState> = checks.iter().map(Check::check_state).collect();
    assert_eq!(
        states,
        [
            CheckState::Pass,
            CheckState::Neutral,
            CheckState::Fail,
            CheckState::Pending,
            CheckState::Fail
        ]
    );
    assert_eq!(rollup(states), CheckState::Fail);
    assert_eq!(rollup([]), CheckState::None);
    assert_eq!(
        rollup([CheckState::Neutral, CheckState::Pass]),
        CheckState::Pass
    );
}

#[test]
fn runs_keep_the_newest_per_workflow_for_the_head() {
    let runs = parse_runs(RUN_LIST.as_bytes()).unwrap();
    assert_eq!(runs[0].database_id, 49351058717);
    assert_eq!(runs[0].check_state(), CheckState::Fail);
    assert_eq!(runs[1].check_state(), CheckState::Pending);
    let head = runs_for_head(&runs, "850c8d1c6f400eb0a37e24e90ab64100b6cb12e7");
    assert_eq!(head.len(), 2, "the older commit's run is left out");
    assert!(runs_for_head(&runs, "nope").is_empty());
}

#[test]
fn issues() {
    let issues = parse_issues(ISSUE_LIST.as_bytes()).unwrap();
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].number, 12);
    assert_eq!(issues[0].labels[0].name, "enhancement");
    assert!(issues[1].labels.is_empty());
}

#[test]
fn issue_parents_from_graphql() {
    assert_eq!(
        parse_issue_parents(include_bytes!("../fixtures/issue_parents.json")).unwrap(),
        vec![(12, 7)]
    );
    assert!(parse_issue_parents(b"{}").is_err());
}

#[test]
fn auth_login_only_when_signed_in() {
    assert_eq!(
        parse_auth_login(include_bytes!("../fixtures/auth_ok.json")).unwrap(),
        Some("me-reviewer".to_string())
    );
    assert_eq!(
        parse_auth_login(include_bytes!("../fixtures/auth_none.json")).unwrap(),
        None
    );
    // An account whose token no longer works is not signed in.
    assert_eq!(
        parse_auth_login(include_bytes!("../fixtures/auth_failed.json")).unwrap(),
        None
    );
}

#[test]
fn default_branch() {
    assert_eq!(
        parse_default_branch(include_bytes!("../fixtures/repo_view.json")).unwrap(),
        "trunk"
    );
}

#[test]
fn a_conversation_is_comments_and_reviews_by_time() {
    let items = parse_timeline(include_bytes!("../fixtures/pr_timeline.json")).unwrap();
    let who: Vec<(&str, &t::TimelineKind)> = items
        .iter()
        .map(|i| (i.author.login.as_str(), &i.kind))
        .collect();
    assert_eq!(
        who,
        [
            ("bob", &t::TimelineKind::Comment),
            (
                "carol",
                &t::TimelineKind::Review("CHANGES_REQUESTED".into())
            ),
            ("ann", &t::TimelineKind::Comment),
            ("carol", &t::TimelineKind::Review("APPROVED".into())),
        ]
    );
    assert!(items[2].edited);
    assert_eq!(items[0].body, "Looks good, see #12.");
    assert!(parse_timeline(b"").unwrap().is_empty());
    assert!(parse_timeline(b"{").is_err());
}

#[test]
fn an_issue_in_full() {
    let i = parse_issue_view(include_bytes!("../fixtures/issue_view.json")).unwrap();
    assert_eq!(i.number, 12);
    assert_eq!(i.state, t::state::OPEN);
    assert_eq!(i.labels, ["bug"]);
    assert_eq!(i.assignees, [t::ForgeUser::new("ann")]);
    assert_eq!(i.author.login, "bob");
    assert_eq!(i.comments.len(), 1);
    assert_eq!(i.comments[0].body, "Can't reproduce.");
    assert!(i.body.starts_with("Steps:"));
}

#[test]
fn a_fork_is_read_from_the_apis_answer() {
    let out = br#"{"id":1,"full_name":"alice/app","owner":{"login":"alice"},
        "clone_url":"https://github.com/alice/app.git","ssh_url":"git@github.com:alice/app.git"}"#;
    let fork = parse_fork(out).unwrap();
    assert_eq!(fork.repo, "alice/app");
    assert_eq!(fork.https, "https://github.com/alice/app.git");
    assert_eq!(fork.ssh, "git@github.com:alice/app.git");
    assert!(parse_fork(b"{}").is_err());
}
