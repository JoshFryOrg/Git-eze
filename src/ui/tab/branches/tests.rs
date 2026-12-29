use super::{GitError, error_text, offer_signin_after_push, plain_error, s};

#[test]
fn optional_signin_is_only_offered_once_for_a_signed_out_github_repo() {
    assert!(offer_signin_after_push(true, true, false));
    assert!(!offer_signin_after_push(true, true, true));
    assert!(!offer_signin_after_push(true, false, false));
    assert!(!offer_signin_after_push(false, true, false));
}

#[test]
fn git_failures_read_as_plain_sentences() {
    let failed = |stderr: &str| GitError::Failed {
        command: "git push".into(),
        code: Some(1),
        stderr: stderr.into(),
    };
    assert_eq!(
        error_text(&failed(" ! [rejected]        main -> main (fetch first)")),
        s::ERR_BEHIND
    );
    assert_eq!(
        error_text(&GitError::Other("this repository has no remote".into())),
        s::ERR_NO_REMOTE
    );
    assert_eq!(error_text(&failed("hook said no")), "hook said no");
    assert_eq!(error_text(&GitError::Cancelled), s::CANCELLED);
    assert_eq!(
        plain_error("fatal: Could not resolve host: x"),
        Some(s::ERR_OFFLINE.get())
    );
    assert_eq!(plain_error("something else"), None);
}
