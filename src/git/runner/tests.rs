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
