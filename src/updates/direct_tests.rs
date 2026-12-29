use super::*;
use crate::forge::github::fake::FakeGh;
use crate::git::Wait as _;
use crate::test_server::{Reply, Request, Server};
use crate::updates::release::{Os, Platform};
use crate::updates::{SelfUpdate, self_update, sha256_file};

const NAME: &str = "git-eze-9.1.0-x86_64-pc-windows-msvc.msi";
const BODY: &[u8] = b"msi bytes";

fn json() -> String {
    format!(
        r#"{{"tag_name":"v9.1.0","draft":false,"assets":[
        {{"name":"{NAME}","digest":null,"browser_download_url":"https://evil.example/x"}},
        {{"name":"{NAME}.sha256"}}]}}"#
    )
}

fn sum(body: &[u8]) -> String {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("f"), body).unwrap();
    sha256_file(&d.path().join("f")).unwrap()
}

/// Answers the API and the two downloads, each download sent on once as GitHub does.
fn releases(checksum: String) -> Server {
    Server::start(move |r: &Request| {
        let host = r.header("host").unwrap_or_default().to_string();
        match r.path.as_str() {
            "/repos/Rix-Group/Git-eze/releases/latest" => Reply::new(200, json()),
            "/file" => Reply::new(200, BODY),
            "/sum" => Reply::new(200, checksum.clone()),
            p if p.ends_with(".sha256") => {
                Reply::new(302, "").header("Location", &format!("http://{host}/sum"))
            }
            p if p.starts_with("/Rix-Group/Git-eze/releases/download/v9.1.0/") => {
                Reply::new(302, "").header("Location", &format!("http://{host}/file"))
            }
            _ => Reply::new(404, ""),
        }
    })
}

fn on(server: &Server) -> Direct {
    Direct::at(&server.url, &[server.url.trim_start_matches("http://")])
}

fn update(server: &Server, work: &Path) -> Result<SelfUpdate, UpdateError> {
    let source = Source::Direct(on(server), CommandLog::default());
    let (repo, rel) = source.latest_app_release().wait()?.unwrap();
    assert_eq!(rel.version(), "9.1.0");
    let win = Platform {
        os: Os::Windows,
        arch: "x86_64",
    };
    let app = work.with_file_name("git-eze.exe");
    self_update(&source, repo, &rel, win, &app, work, Path::new("tar")).wait()
}

#[test]
fn an_update_without_gh_is_checked_and_sends_no_credential() {
    let server = releases(sum(BODY));
    let tmp = tempfile::tempdir().unwrap();
    let work = tmp.path().join("w");
    let got = update(&server, &work).unwrap();
    assert_eq!(got, SelfUpdate::Installer(work.join(NAME)));
    assert_eq!(std::fs::read(work.join(NAME)).unwrap(), BODY);
    let seen = server.seen();
    assert_eq!(seen.len(), 5);
    for r in seen {
        assert_eq!(
            (r.method.as_str(), r.header("user-agent")),
            ("GET", Some(AGENT))
        );
        for secret in ["authorization", "cookie"] {
            assert_eq!(r.header(secret), None);
        }
    }
}

#[test]
fn a_download_that_does_not_match_is_deleted() {
    let server = releases(sum(b"something else"));
    let tmp = tempfile::tempdir().unwrap();
    let work = tmp.path().join("w");
    let e = update(&server, &work).unwrap_err();
    assert!(matches!(e, UpdateError::ChecksumMismatch { .. }), "{e}");
    assert!(!work.join(NAME).exists());
}

#[test]
fn a_redirect_to_any_other_host_is_refused() {
    let other = Server::start(|_: &Request| Reply::new(200, "taken"));
    let to = other.url.clone();
    let server = Server::start(move |_: &Request| {
        Reply::new(302, "").header("Location", &format!("{to}/x"))
    });
    let d = tempfile::tempdir().unwrap();
    let got = on(&server).download("o/r", "v1", "a.msi", d.path());
    assert_eq!(got, Err(UpdateError::OtherHost));
    assert_eq!(on(&server).latest("o/r"), Err(UpdateError::OtherHost));
    assert!(other.seen().is_empty(), "never asked");
}

#[test]
fn only_https_on_the_fixed_hosts_is_allowed() {
    let d = Direct::new(API, SITE, API_HOSTS, FILE_HOSTS);
    let yes = |u: &str| d.allowed(u, &d.file_hosts);
    assert!(yes("https://github.com/o/r"));
    assert!(yes("https://release-assets.githubusercontent.com/x?sig=1"));
    for no in [
        "http://github.com/o/r",
        "https://github.com:8443/o/r",
        "https://me:pw@github.com/o/r",
        "https://github.com.evil.example/",
        "https://raw.githubusercontent.com/x",
        "/relative",
        "file:///etc/passwd",
    ] {
        assert!(!yes(no), "{no}");
    }
    assert!(!d.allowed("https://github.com/x", &d.api_hosts));
}

#[test]
fn limits_and_being_offline_are_said_plainly() {
    let server = Server::start(|_: &Request| {
        Reply::new(403, "API rate limit exceeded for 203.0.113.9")
            .header("x-ratelimit-remaining", "0")
            .header("x-ratelimit-reset", "1")
    });
    assert_eq!(
        on(&server).latest("o/r"),
        Err(UpdateError::RateLimited(Some(1)))
    );
    assert_eq!(minutes_until(Some(1_000), 100), Some(15));
    assert_eq!(minutes_until(None, 100), None);
    let refused = Server::start(|_: &Request| Reply::new(403, "no"));
    let e = on(&refused).latest("o/r").unwrap_err();
    assert!(matches!(e, UpdateError::Failed(_)), "{e}");
    let none = Server::start(|_: &Request| Reply::new(404, ""));
    assert_eq!(on(&none).latest("o/r"), Ok(None));
    assert_eq!(Direct::github().latest("o/r"), Err(UpdateError::Offline));
}

#[test]
fn a_file_over_the_limit_is_stopped_and_removed() {
    let server = Server::start(|_: &Request| Reply::new(200, vec![7u8; 2000]));
    let mut direct = on(&server);
    direct.max_file = 1000;
    let d = tempfile::tempdir().unwrap();
    let got = direct.download("o/r", "v1", "a.msi", d.path());
    assert_eq!(got, Err(UpdateError::TooLarge));
    assert!(!d.path().join("a.msi").exists());
}

#[test]
fn a_name_that_would_change_the_address_is_refused() {
    let server = Server::start(|_: &Request| Reply::new(200, "x"));
    let d = tempfile::tempdir().unwrap();
    for bad in ["../a", "a/b", "a?b", "a#b", "a%2fb", "", ".."] {
        let got = on(&server).download("o/r", "v1", bad, d.path());
        assert_eq!(got, Err(UpdateError::OtherHost), "{bad}");
    }
    assert!(server.seen().is_empty());
}

#[test]
fn gh_comes_first_while_it_works() {
    let f = FakeGh::new();
    let log = CommandLog::default();
    let auth = include_str!("../forge/github/fixtures/auth_ok.json");
    f.answer("auth-status", auth);
    assert!(matches!(
        source(&f.program, &log, None).wait(),
        Source::Gh(_)
    ));
    let auth = include_str!("../forge/github/fixtures/auth_none.json");
    f.answer("auth-status", auth);
    assert!(matches!(
        source(&f.program, &log, None).wait(),
        Source::Direct(..)
    ));
    let missing = f.dir.path().join("nope");
    assert!(matches!(
        source(&missing, &log, None).wait(),
        Source::Direct(..)
    ));
}

#[test]
fn a_check_without_gh_still_finds_the_apps_own_update() {
    let server = releases(sum(BODY));
    let gh = std::path::Path::new("no-such-gh");
    let git = std::path::Path::new("git");
    let log = CommandLog::default();
    let r = super::super::check_with(
        super::super::Programs::needed(git, gh),
        &log,
        None,
        &on(&server),
    )
    .wait();
    assert_eq!(r.gh, GhState::Missing);
    assert_eq!(r.app_update_to_offer(None).as_deref(), Some("9.1.0"));
    // The other programs still need gh.
    for t in r.tools.iter().filter(|t| t.tool != super::super::Tool::App) {
        assert_eq!(t.latest, None);
    }
    assert_eq!(server.seen().len(), 1);
}
