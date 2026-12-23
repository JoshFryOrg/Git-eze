#[test]
fn a_dry_run_records_user_commands_and_still_runs_reads() {
    let tmp = tempfile::tempdir().unwrap();
    let mut r = super::Runner::new("git", tmp.path(), super::CommandLog::default());
    r.dry_run = true;
    // A user command is recorded, not run (an init would make a .git folder).
    assert!(r.run(["init", "-q"], super::Mode::User).unwrap().is_empty());
    assert!(!tmp.path().join(".git").exists());
    // A read still runs.
    assert!(
        !r.run(["--version"], super::Mode::Background)
            .unwrap()
            .is_empty()
    );
    let log = r.log.snapshot();
    assert!(log[0].dry_run && log[0].exit_code.is_none());
    assert!(!log[1].dry_run && log[1].exit_code == Some(0));
}

use super::*;
use std::path::Path;

#[test]
fn quotes_only_when_needed() {
    let args: Vec<OsString> = ["log", "--format=%H", "a b", "it's"]
        .iter()
        .map(OsString::from)
        .collect();
    assert_eq!(
        display_command(Path::new("/usr/bin/git"), &args),
        r"git log --format=%H 'a b' 'it'\''s'"
    );
}

#[test]
fn progress_line_is_the_last_redraw() {
    let err = b"Cloning into 'x'...\nReceiving objects:  10% (1/10)\rReceiving objects: 100% (10/10), done.\r\n";
    assert_eq!(
        last_progress_line(err).as_deref(),
        Some("Receiving objects: 100% (10/10), done.")
    );
    assert_eq!(last_progress_line(b"\r\n"), None);
}

#[test]
fn streams_and_cancels() {
    let log = CommandLog::default();
    let r = Runner::new("git", std::env::temp_dir(), log.clone());
    let p = Progress::default();
    assert!(r.run_streaming(["--version"], Mode::Background, &p).is_ok());
    let p = Progress::default();
    p.cancel();
    // `git var -l`-style quick commands may finish before the kill; either way it is logged.
    let res = r.run_streaming(["--version"], Mode::Background, &p);
    assert!(res.is_ok() || matches!(res, Err(GitError::Cancelled)));
    assert_eq!(log.len(), 2);
}

#[test]
fn records_failures_in_the_log() {
    let log = CommandLog::default();
    let r = Runner::new("git", std::env::temp_dir(), log.clone());
    let err = r
        .run(["definitely-not-a-git-command"], Mode::Background)
        .unwrap_err();
    assert!(matches!(err, GitError::Failed { .. }));
    assert_eq!(log.len(), 1);
    assert_ne!(log.snapshot()[0].exit_code, Some(0));
}

#[test]
fn a_password_in_an_address_is_never_shown() {
    for (text, shown) in [
        ("https://github.com/o/r.git", "https://github.com/o/r.git"),
        ("https://alice@example.com/r", "https://alice@example.com/r"),
        (
            "https://alice:s3cret@example.com/r",
            "https://alice:***@example.com/r",
        ),
        (
            "https://a:p@ss@example.com/r x",
            "https://a:***@example.com/r x",
        ),
        ("git@host:o/r.git", "git@host:o/r.git"),
        ("https://example.com/a@b", "https://example.com/a@b"),
        (
            "unable to access 'https://x-access-token:tok@example.com/r/': 403, see http://b:c@d",
            "unable to access 'https://x-access-token:***@example.com/r/': 403, see http://b:***@d",
        ),
    ] {
        assert_eq!(hide_passwords(text), shown);
    }
    let token = "t".repeat(40);
    assert_eq!(
        hide_passwords(&format!("https://{token}@example.com/r")),
        "https://***@example.com/r"
    );

    // Neither the log nor the error holds it, whatever git says.
    let tmp = tempfile::tempdir().unwrap();
    let r = Runner::new("git", tmp.path(), CommandLog::default());
    let url = "nosuch://alice:s3cret@host.invalid/r";
    let err = r.run(["ls-remote", url], Mode::Background).unwrap_err();
    assert!(!format!("{err} {err:?}").contains("s3cret"), "{err:?}");
    let log = r.log.snapshot();
    assert!(!log[0].display.contains("s3cret") && !log[0].stderr.contains("s3cret"));
    assert!(log[0].display.contains("alice:***"));
}

/// The folder decides the repository, not what a hook or a shell left in the environment. The
/// test runs itself again with those set, as changing them here would reach other tests.
#[test]
fn an_inherited_git_dir_never_aims_at_another_repository() {
    const INNER: &str = "GIT_EZE_TEST_INHERITED";
    if let Some(dir) = std::env::var_os(INNER) {
        let r = Runner::new("git", dir, CommandLog::default());
        let args = ["rev-parse", "--absolute-git-dir"];
        assert!(r.run(args, Mode::Background).is_ok(), "the folder's own");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    crate::git::repo::testutil::init(tmp.path());
    let me = std::env::current_exe().unwrap();
    let out = std::process::Command::new(me)
        .args([
            "--exact",
            "git::runner::tests::an_inherited_git_dir_never_aims_at_another_repository",
        ])
        .env(INNER, tmp.path())
        .env("GIT_DIR", tmp.path().join("elsewhere"))
        .env("GIT_INDEX_FILE", tmp.path().join("no-index"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
}
