use super::*;
use crate::git::Wait as _;
use crate::git::repo::testutil;
use std::sync::Mutex;

type Call = (String, String, Option<Value>);

#[derive(Default)]
struct Mock {
    replies: Mutex<std::collections::VecDeque<Value>>,
    expected_token: Mutex<Option<String>>,
    calls: Mutex<Vec<Call>>,
}
impl Transport for Mock {
    fn send(
        &self,
        method: &str,
        url: &str,
        token: &str,
        body: Option<&Value>,
    ) -> Result<Value, GitError> {
        if let Some(expected) = self.expected_token.lock().unwrap().as_ref() {
            assert_eq!(token, expected);
        }
        assert!(matches!(
            token,
            "secret-alice" | "secret-bob" | "secret-default"
        ));
        self.calls
            .lock()
            .unwrap()
            .push((method.into(), url.into(), body.cloned()));
        Ok(self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Value::Null))
    }
}
fn backend() -> (tempfile::TempDir, Bitbucket, Arc<Mock>) {
    let tmp = tempfile::tempdir().unwrap();
    testutil::init(tmp.path());
    let repo = testutil::user_repo(tmp.path());
    repo.git
        .run(["config", "--local", "credential.helper", ""], Mode::User)
        .unwrap();
    repo.git.run(["config", "--local", "--add", "credential.helper",
        "!f() { while IFS= read -r l; do case $l in username=*) u=${l#username=};; esac; done; u=${u:-default}; printf 'username=%s\\npassword=secret-%s\\n' \"$u\" \"$u\"; printf 'secret-helper-diagnostic\\n' >&2; }; f"], Mode::User).unwrap();
    let mock = Arc::new(Mock::default());
    let mut b = Bitbucket::new(
        "git",
        tmp.path(),
        CommandLog::default(),
        "team/repo",
        Some("bitbucket.org"),
    )
    .with_transport(mock.clone());
    b.runner.env.extend(repo.git.env);
    (tmp, b, mock)
}
#[test]
fn saved_username_and_default_are_selected_by_git_without_logging_secrets() {
    let (_tmp, b, mock) = backend();
    for name in [Some("alice"), Some("bob"), None] {
        if let Some(name) = name {
            b.runner
                .run(
                    [
                        "config",
                        "--local",
                        "credential.https://bitbucket.org.username",
                        name,
                    ],
                    Mode::User,
                )
                .unwrap();
        } else {
            b.runner
                .run(
                    [
                        "config",
                        "--local",
                        "--unset",
                        "credential.https://bitbucket.org.username",
                    ],
                    Mode::User,
                )
                .unwrap();
        }
        *mock.expected_token.lock().unwrap() =
            Some(format!("secret-{}", name.unwrap_or("default")));
        mock.replies
            .lock()
            .unwrap()
            .push_back(json!({"nickname": name.unwrap_or("default")}));
        assert_eq!(
            b.availability().wait(),
            Availability::Ready {
                login: name.unwrap_or("default").into()
            }
        );
    }
    for e in b.runner.log.snapshot() {
        assert!(!e.display.contains("secret-"));
        assert!(!e.stderr.contains("secret-"));
    }
    assert_eq!(mock.calls.lock().unwrap().len(), 3);
    assert_eq!(
        b.runner
            .log
            .snapshot()
            .iter()
            .filter(|e| e.display.starts_with("Bitbucket GET "))
            .count(),
        3
    );
}
#[test]
fn pagination_is_complete_and_refuses_credential_exfiltration_and_loops() {
    let (_tmp, b, mock) = backend();
    mock.replies.lock().unwrap().extend([
        json!({"values": [{"id": 1}], "next": format!("{API}repositories/team/repo/pullrequests?page=2")}),
        json!({"values": [{"id": 2}]}),
    ]);
    assert_eq!(b.change_requests().wait().unwrap().len(), 2);
    mock.replies
        .lock()
        .unwrap()
        .push_back(json!({"values": [], "next": "https://evil.example/2.0/"}));
    assert!(
        b.change_requests()
            .wait()
            .unwrap_err()
            .to_string()
            .contains("unsafe")
    );
    assert_eq!(mock.calls.lock().unwrap().len(), 3);
    mock.replies.lock().unwrap().push_back(json!({"values": [], "next": format!("{API}repositories/team/repo/pullrequests?state=OPEN&pagelen=100")}));
    assert!(
        b.change_requests()
            .wait()
            .unwrap_err()
            .to_string()
            .contains("repeated")
    );
}
#[test]
fn writes_preserve_text_and_use_provider_actions_and_dry_run_is_offline() {
    let (_tmp, mut b, mock) = backend();
    mock.replies.lock().unwrap().push_back(
        json!({"links": {"html": {"href": "https://bitbucket.org/team/repo/pull-requests/9"}}}),
    );
    let new = NewChangeRequest {
        head: "feature".into(),
        base: "main".into(),
        title: "quote \" newline\n".into(),
        body: "private body\n$()`".into(),
        draft: true,
        ..Default::default()
    };
    assert!(
        b.create_change_request(&new)
            .wait()
            .unwrap()
            .ends_with("/9")
    );
    b.review(9, ReviewKind::RequestChanges, "").wait().unwrap();
    b.merge(9, MergeMethod::Squash, true).wait().unwrap();
    let calls = mock.calls.lock().unwrap();
    assert_eq!(calls[0].2.as_ref().unwrap()["description"], new.body);
    assert!(calls[1].1.ends_with("/request-changes"));
    assert_eq!(calls[2].2.as_ref().unwrap()["merge_strategy"], "squash");
    drop(calls);
    b.runner.dry_run = true;
    let count = b.runner.log.len();
    b.comment(9, "do not send").wait().unwrap();
    assert_eq!(mock.calls.lock().unwrap().len(), 3);
    assert_eq!(b.runner.log.len(), count + 1);
    assert!(b.runner.log.snapshot().last().unwrap().dry_run);
    assert!(
        !b.capabilities().issues && !b.capabilities().releases && !b.capabilities().check_reruns
    );
}
#[test]
fn neutral_mapping_covers_forks_reviews_files_and_checks() {
    let v = json!({"id": 8,"title":"change","description":"body","state":"MERGED","draft":true,
        "author":{"nickname":"alice"},"source":{"branch":{"name":"topic"},"commit":{"hash":"abc"},"repository":{"uuid":"fork"}},
        "destination":{"branch":{"name":"main"},"commit":{"hash":"def"},"repository":{"uuid":"upstream"}},
        "participants":[{"role":"REVIEWER","user":{"nickname":"bob"},"state":"changes_requested"}],"reviewers":[{"nickname":"bob"}]});
    let d = model::detail(&v);
    assert!(d.from_fork && d.is_draft);
    assert_eq!(d.state, state::MERGED);
    assert_eq!(d.review_decision, review::CHANGES_REQUESTED);
    assert_eq!(d.reviews[0].author.login, "bob");
    assert_eq!(
        model::file(&json!({"old":{"path":"deleted"},"new":null,"lines_removed":4})).path,
        "deleted"
    );
    assert_eq!(
        model::check(&json!({"state":"FAILED"})).state,
        CheckState::Fail
    );
}
#[test]
fn cloud_detection_does_not_advertise_server_support() {
    let overrides = std::collections::BTreeMap::new();
    for url in [
        "git@bitbucket.org:team/repo.git",
        "https://bitbucket.org/team/repo.git",
        "ssh://git@bitbucket.org/team/repo",
    ] {
        assert_eq!(
            crate::forge::detect(url, &overrides).kind,
            ForgeKind::Bitbucket
        );
    }
    let overrides = [("bb.example".into(), ForgeKind::Bitbucket)]
        .into_iter()
        .collect();
    assert_eq!(
        crate::forge::detect("https://bb.example/team/repo", &overrides).kind,
        ForgeKind::Plain
    );
}

#[test]
fn failed_helper_diagnostics_are_never_logged_or_returned() {
    let (_tmp, b, _) = backend();
    let mut setup = b.runner.clone();
    setup.log = CommandLog::default();
    setup
        .run(
            ["config", "--local", "--unset-all", "credential.helper"],
            Mode::User,
        )
        .unwrap();
    setup
        .run(
            [
                "config",
                "--local",
                "credential.helper",
                "!printf 'password=secret-leak\\n' >&2; exit 1",
            ],
            Mode::User,
        )
        .unwrap();
    let error = b.default_branch().wait().unwrap_err();
    assert!(!error.to_string().contains("secret-leak"));
    for entry in b.runner.log.snapshot() {
        assert!(!entry.stderr.contains("secret-leak"));
    }
}

#[test]
fn checkout_fetches_the_fork_branch_through_git_and_respects_dry_run() {
    let (_tmp, mut b, mock) = backend();
    mock.replies.lock().unwrap().push_back(
        json!({"source": {"branch": {"name": "topic"}, "repository": {"full_name": "fork/repo"}}}),
    );
    b.runner.dry_run = true;
    b.checkout(9).wait().unwrap();
    let log = b.runner.log.snapshot();
    let fetch = log.iter().find(|e| e.display.contains(" fetch ")).unwrap();
    assert!(
        fetch.dry_run
            && fetch
                .display
                .contains("https://bitbucket.org/fork/repo.git")
            && fetch.display.contains("refs/heads/topic")
    );
    assert!(
        log.iter()
            .any(|e| e.dry_run && e.display.contains("switch --detach FETCH_HEAD"))
    );
}

#[test]
fn http_path_account_lookup_keeps_the_origin_suffix() {
    let (_tmp, b, mock) = backend();
    let mut setup = b.runner.clone();
    setup.log = CommandLog::default();
    setup
        .run(
            [
                "config",
                "--local",
                "remote.origin.url",
                "https://bitbucket.org/team/repo",
            ],
            Mode::User,
        )
        .unwrap();
    setup
        .run(
            ["config", "--local", "credential.useHttpPath", "true"],
            Mode::User,
        )
        .unwrap();
    setup
        .run(
            ["config", "--local", "--unset-all", "credential.helper"],
            Mode::User,
        )
        .unwrap();
    setup.run(["config", "--local", "credential.helper", "!f() { while IFS= read -r l; do case $l in path=*) p=${l#path=};; esac; done; [ \"$p\" = team/repo ] || exit 1; printf 'username=default\\npassword=secret-default\\n'; }; f"], Mode::User).unwrap();
    mock.replies
        .lock()
        .unwrap()
        .push_back(json!({"nickname":"default"}));
    assert_eq!(
        b.availability().wait(),
        Availability::Ready {
            login: "default".into()
        }
    );
}
