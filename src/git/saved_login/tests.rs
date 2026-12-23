use super::*;
use crate::git::repo::testutil;
use crate::git::{CommandLog, Wait};
use crate::test_server::{Reply, Request, Server};
use std::path::Path;

const PASSWORD: &str = "made-up pa$$word=1";

/// `me:made-up pa$$word=1` in base64.
const AUTH: &str = "Basic bWU6bWFkZS11cCBwYSQkd29yZD0x";

/// A git server with one empty branch list that wants the name and password.
fn git_server() -> Server {
    Server::start(|r: &Request| {
        if r.header("authorization") != Some(AUTH) {
            return Reply::new(401, "no").header("WWW-Authenticate", "Basic realm=\"test\"");
        }
        let line = "0000000000000000000000000000000000000000 capabilities^{}\0agent=test\n";
        let body = format!(
            "001e# service=git-upload-pack\n0000{:04x}{line}0000",
            line.len() + 4
        );
        Reply::new(200, body).header(
            "Content-Type",
            "application/x-git-upload-pack-advertisement",
        )
    })
}

/// A repository whose remote is `address`, keeping logins with `helper`.
fn repo(dir: &Path, address: &str, helper: Option<&str>) -> Repo {
    testutil::init(dir);
    testutil::git(dir, &["remote", "add", "origin", address]);
    // Switches the machine's own helpers off before the test's.
    testutil::git(dir, &["config", "--add", "credential.helper", ""]);
    if let Some(h) = helper {
        testutil::git(dir, &["config", "--add", "credential.helper", h]);
    }
    testutil::user_repo(dir)
}

/// A server on this computer has no HTTPS: the target is made by hand.
fn target(server: &Server) -> Target {
    Target {
        remote: "origin".into(),
        url: server.url.clone(),
        host: server.url.replace("http://", ""),
        path: "team/app.git".into(),
        user: None,
    }
}

fn store(dir: &Path) -> (std::path::PathBuf, String) {
    let file = dir.join("kept");
    let helper = format!("store --file={}", crate::git::rebase::sh_path(&file));
    (file, helper)
}

fn nothing_shows_it(log: &CommandLog) {
    for e in log.snapshot() {
        let text = format!("{} {}", e.display, e.stderr);
        assert!(!text.contains("made-up"), "{text}");
    }
}

#[test]
fn only_https_remotes_take_a_login() {
    let t = Target::new("origin", "https://me:old@git.example.com:8443/team/app.git").unwrap();
    assert_eq!(t.url, "https://git.example.com:8443");
    assert_eq!(
        (t.path.as_str(), t.user.as_deref()),
        ("team/app.git", Some("me"))
    );
    assert!(!format!("{t:?}").contains("old"));
    for no in [
        "http://git.example.com/a",
        "git@github.com:o/r.git",
        "ssh://h/r",
        "/tmp/r",
    ] {
        assert_eq!(Target::new("origin", no), None, "{no}");
    }
}

#[test]
fn hosts_that_take_tokens_only_are_known() {
    let only = |a: &str| Target::new("origin", a).unwrap().tokens_only();
    for yes in [
        "https://github.com/o/r",
        "https://bitbucket.org/o/r",
        "https://me@dev.azure.com/o/p/_git/r",
        "https://org.visualstudio.com/p/_git/r",
    ] {
        assert!(only(yes), "{yes}");
    }
    for no in [
        "https://gitlab.com/o/r",
        "https://codeberg.org/o/r",
        "https://notgithub.com/o/r",
    ] {
        assert!(!only(no), "{no}");
    }
}

#[test]
fn a_login_is_kept_by_git_and_tried_on_the_server() {
    let tmp = tempfile::tempdir().unwrap();
    let server = git_server();
    let dir = tmp.path().join("r");
    std::fs::create_dir(&dir).unwrap();
    let (kept, helper) = store(tmp.path());
    let repo = repo(&dir, &format!("{}/team/app.git", server.url), Some(&helper));
    let t = target(&server);
    assert_eq!(keeper(&repo.git, &t).wait(), Keeper::PlainFile);
    repo.save_login(&t, " me ", Secret::typed(PASSWORD.into()))
        .wait()
        .unwrap();
    assert!(
        std::fs::read_to_string(&kept)
            .unwrap()
            .contains("me:made-up")
    );
    assert!(
        server
            .seen()
            .iter()
            .any(|r| r.header("authorization") == Some(AUTH))
    );
    assert_eq!(repo.login_name(&t).wait().as_deref(), Some("me"));
    // The app keeps no copy of its own, and nothing it logs shows it.
    let config = std::fs::read_to_string(dir.join(".git/config")).unwrap();
    assert!(!config.contains("made-up"));
    nothing_shows_it(&repo.git.log);
    forget(&repo.git, &t, "me").wait().unwrap();
    assert!(!std::fs::read_to_string(&kept).unwrap().contains("made-up"));
}

#[test]
fn a_refused_password_is_forgotten_so_it_can_be_typed_again() {
    let tmp = tempfile::tempdir().unwrap();
    let server = git_server();
    let dir = tmp.path().join("r");
    std::fs::create_dir(&dir).unwrap();
    let (kept, helper) = store(tmp.path());
    let repo = repo(&dir, &format!("{}/team/app.git", server.url), Some(&helper));
    let t = target(&server);
    let e = repo
        .save_login(&t, "me", Secret::typed("made-up wrong".into()))
        .wait()
        .unwrap_err();
    assert!(matches!(e, LoginError::Refused), "{e:?}");
    assert!(!format!("{e} {e:?}").contains("made-up"));
    assert!(
        !std::fs::read_to_string(&kept)
            .unwrap_or_default()
            .contains("made-up")
    );
    assert_eq!(repo.login_name(&t).wait(), None);
    nothing_shows_it(&repo.git.log);
    repo.save_login(&t, "me", Secret::typed(PASSWORD.into()))
        .wait()
        .unwrap();
}

#[test]
fn nothing_is_taken_when_git_has_nowhere_to_keep_it() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo(tmp.path(), "https://git.example.com/a/b.git", None);
    let t = repo.login_target().wait().unwrap();
    assert_eq!(
        (t.remote.as_str(), t.host.as_str()),
        ("origin", "git.example.com")
    );
    assert_eq!(keeper(&repo.git, &t).wait(), Keeper::Nobody);
    let e = repo
        .save_login(&t, "me", Secret::typed(PASSWORD.into()))
        .wait();
    assert!(matches!(e, Err(LoginError::Nobody)));
    // One that takes it and drops it is found out.
    testutil::git(
        tmp.path(),
        &["config", "--add", "credential.helper", "!cat >/dev/null; :"],
    );
    let e = repo
        .save_login(&t, "me", Secret::typed(PASSWORD.into()))
        .wait();
    assert!(matches!(e, Err(LoginError::NotKept)), "{e:?}");
    nothing_shows_it(&repo.git.log);
}

#[test]
fn a_name_or_password_cannot_add_lines_of_its_own() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo(
        tmp.path(),
        "https://bob@git.example.com/a/b.git",
        Some("store"),
    );
    let t = repo.login_target().wait().unwrap();
    let save = |user: &str, p: &str| {
        repo.save_login(&t, user, Secret::typed(p.into()))
            .wait()
            .unwrap_err()
    };
    assert!(matches!(
        save("bob\nhost=evil.example", "x"),
        LoginError::BadText
    ));
    assert!(matches!(
        save("bob", "x\nhost=evil.example"),
        LoginError::BadText
    ));
    assert!(matches!(save("", "x"), LoginError::NoName));
    assert!(matches!(save("bob", ""), LoginError::NoSecret));
    assert!(matches!(save("eve", "x"), LoginError::AddressNames(u) if u == "bob"));
}

#[test]
fn helpers_are_told_apart() {
    for (helper, want) in [
        ("", Keeper::Nobody),
        ("store --file=/x", Keeper::PlainFile),
        ("/usr/lib/git-core/git-credential-store", Keeper::PlainFile),
        ("cache --timeout=60", Keeper::Memory),
        ("manager", Keeper::Helper),
        ("!'gh' auth git-credential", Keeper::Helper),
    ] {
        assert_eq!(Keeper::of(helper), want, "{helper}");
    }
}
