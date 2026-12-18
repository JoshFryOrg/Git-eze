//! Signing in with a fine-grained personal access token (phase 15b): the pure parts of the
//! Accounts page's step-by-step guide. The app never sees the token: the user pastes it into gh's
//! own prompt in a terminal the app opens, or into the app's masked field, which hands it to gh
//! on standard input at once and forgets it; gh stores it. The app then points this repository's git at that gh account (a repo-local
//! credential helper, written by the user's git) and reads back who is signed in and where gh
//! keeps the token (`gh auth status --json hosts`, never `--show-token`).
//!
//! The sign-in step is an [`Entry`]: the token pasted into the app's own masked field
//! ([`paste_login`]: handed straight to `gh auth login --with-token` on standard input, never
//! stored, logged or written anywhere; maintainer's decision, 2026-12-15), or gh's own prompt in
//! a terminal, or gh's browser flow. The steps around it are the same for each.

use std::path::Path;

use serde::Deserialize;

use super::accounts;
use crate::git::{CommandLog, GitError, Mode, Runner};

/// Where a fine-grained token is created.
pub const TOKEN_PAGE_URL: &str = "https://github.com/settings/personal-access-tokens/new";

/// How the user signs in to gh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// gh asks "How would you like to authenticate?"; the user picks "Paste an authentication
    /// token" and pastes it there.
    Token,
    /// gh's browser flow with a one-time code (`--web`).
    Browser,
}

/// `gh auth login ... --with-token`: gh reads the token from standard input. The token is never
/// an argument, so it is never in the command log.
pub fn paste_args() -> Vec<String> {
    let mut a = login_args(Method::Token);
    a.push("--with-token".into());
    a
}

/// Overwrites the token's bytes before they are freed (best effort, no extra dependency).
fn wipe(token: String) {
    let mut b = token.into_bytes();
    b.iter_mut().for_each(|x| *x = 0);
    std::hint::black_box(&b);
}

/// Signs in to gh in `config_dir` with a pasted token: handed straight to gh on standard input,
/// then wiped. Only the argument vector is logged (`Runner` never logs input).
pub async fn paste_login(
    gh: &Path,
    log: &CommandLog,
    config_dir: &Path,
    token: String,
) -> Result<(), GitError> {
    let mut line = token.trim().to_string();
    wipe(token);
    if line.is_empty() {
        return Err(GitError::Other("empty token".into()));
    }
    line.push('\n');
    std::fs::create_dir_all(config_dir).map_err(|e| GitError::Other(e.to_string()))?;
    let r = accounts::runner_in(gh, &std::env::temp_dir(), log.clone(), Some(config_dir));
    let out = r
        .run_with_input_async(paste_args(), Mode::User, Some(line.as_bytes()))
        .await;
    wipe(line);
    out.map(|_| ())
}

/// gh's browser sign-in into `config_dir` (created first), without a terminal: gh prints the
/// one-time code and the page into `progress` (read with `signin_flow::device_prompt`) and waits
/// until the browser finishes or `progress.cancel()` kills it. No token passes through the app.
pub async fn browser_login(
    gh: &Path,
    log: &CommandLog,
    config_dir: &Path,
    progress: &crate::git::runner::Progress,
) -> Result<(), GitError> {
    std::fs::create_dir_all(config_dir).map_err(|e| GitError::Other(e.to_string()))?;
    let r = accounts::runner_in(gh, &std::env::temp_dir(), log.clone(), Some(config_dir));
    r.run_streaming_async(login_args(Method::Browser), Mode::User, progress)
        .await
        .map(|_| ())
}

/// `gh auth login` for `method`. The host and protocol are answered by flags, so gh asks only
/// "Authenticate Git with your GitHub credentials?" and how to sign in.
pub fn login_args(method: Method) -> Vec<String> {
    match method {
        Method::Browser => accounts::login_args(),
        Method::Token => v(&[
            "auth",
            "login",
            "--hostname",
            "github.com",
            "--git-protocol",
            "https",
        ]),
    }
}

/// The OS families the install commands are written for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    Macos,
    Linux,
}

impl Os {
    pub fn current(os: &str) -> Os {
        match os {
            "windows" => Os::Windows,
            "macos" => Os::Macos,
            _ => Os::Linux,
        }
    }
}

/// How to install gh on each OS, this OS first: (OS name, command).
pub fn install_commands(current: Os) -> Vec<(&'static str, &'static str)> {
    let all = [
        (
            Os::Windows,
            "Windows",
            "winget install --id GitHub.cli --source winget",
        ),
        (Os::Macos, "macOS", "brew install gh"),
        (
            Os::Linux,
            "Linux",
            "sudo apt install gh   (or see https://github.com/cli/cli#installation)",
        ),
    ];
    let mut out: Vec<_> = all.iter().filter(|a| a.0 == current).collect();
    out.extend(all.iter().filter(|a| a.0 != current));
    out.into_iter().map(|a| (a.1, a.2)).collect()
}

/// The install command for `os` as an argument vector the app can start in a terminal, when it
/// needs no administrator password (winget, Homebrew); `None` on Linux, where the command is
/// shown to copy instead.
pub fn install_argv(os: Os) -> Option<Vec<String>> {
    match os {
        Os::Windows => Some(v(&[
            "winget",
            "install",
            "--id",
            "GitHub.cli",
            "--source",
            "winget",
        ])),
        Os::Macos => Some(v(&["brew", "install", "gh"])),
        Os::Linux => None,
    }
}

/// Whether gh is installed, and its version: `gh --version` through `Runner`.
pub async fn gh_version(gh: &Path, log: &CommandLog) -> Option<String> {
    let r = accounts::runner_in(gh, &std::env::temp_dir(), log.clone(), None);
    let out = r
        .run_async(v(&["--version"]), Mode::Background)
        .await
        .ok()?;
    crate::updates::version::parse_gh(&String::from_utf8_lossy(&out))
}

// Git over HTTPS through one gh account, this repository only

/// The repo-local key git reads github.com helpers from.
pub const HELPER_KEY: &str = "credential.https://github.com.helper";

/// The helper line. git runs a `!` helper through `sh` (Git for Windows too) and appends the
/// action (`get`, `store`, `erase`) to it, so paths are single-quoted with forward slashes and
/// the action lands on gh. It fails closed: gh is asked only when the folder's `hosts.yml` has a
/// github.com sign-in. Without that guard gh falls back to the unkeyed `gh:github.com` entry in
/// the system credential store, which belongs to whichever account last signed in anywhere
/// (gh's `AuthConfig::ActiveToken`, then `TokenFromKeyring(host)` with an empty user), so an
/// unused folder would hand git the user's default account.
pub fn helper_value(gh: &Path, config_dir: &Path) -> String {
    format!(
        "!D={}; grep -qs '^github[.]com:' \"$D/hosts.yml\" && {}=\"$D\" {} auth git-credential",
        crate::git::rebase::sh_path(config_dir),
        accounts::CONFIG_DIR_ENV,
        crate::git::rebase::sh_path(gh)
    )
}

/// The three `git config --local` calls, in order: remove this key's helpers, an empty entry
/// (so a helper from the global or system config is not asked first), then gh's.
pub fn helper_args(gh: &Path, config_dir: &Path) -> [Vec<String>; 3] {
    [
        v(&["config", "--local", "--unset-all", "--", HELPER_KEY]),
        v(&["config", "--local", "--add", "--", HELPER_KEY, ""]),
        v(&[
            "config",
            "--local",
            "--add",
            "--",
            HELPER_KEY,
            &helper_value(gh, config_dir),
        ]),
    ]
}

/// Whether the repo-local helpers (one per line, `git config --local --get-all`) send github.com
/// to gh with `config_dir`.
pub fn helper_is_set(local_helpers: &str, gh: &Path, config_dir: &Path) -> bool {
    let want = helper_value(gh, config_dir);
    local_helpers.lines().any(|l| l.trim() == want)
}

/// The repo-local github.com helpers, one per line (empty when none).
pub async fn local_helpers(git: &Runner) -> String {
    git.run_accepting_with_input_async(
        v(&["config", "--local", "--get-all", "--", HELPER_KEY]),
        Mode::Background,
        None,
        &[0, 1],
    )
    .await
    .map(|o| String::from_utf8_lossy(&o).into_owned())
    .unwrap_or_default()
}

/// Sets the helper in the repository at `git`'s folder (`git` runs there, `Mode::User`).
pub async fn use_account_for_git(
    git: &Runner,
    gh: &Path,
    config_dir: &Path,
) -> Result<(), GitError> {
    let [unset, empty, helper] = helper_args(gh, config_dir);
    // Exit 5: nothing to remove.
    git.run_accepting_with_input_async(unset, Mode::User, None, &[0, 5])
        .await?;
    git.run_async(empty, Mode::User).await?;
    git.run_async(helper, Mode::User).await.map(|_| ())
}

// The check

/// Where gh keeps an account's token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Store {
    /// The system credential store.
    Keyring,
    /// A plain text file (gh's `hosts.yml`): gh fell back, or `--insecure-storage` was used.
    PlainText(String),
    /// An environment variable such as `GH_TOKEN`.
    Environment(String),
}

/// One github.com account from `gh auth status --json hosts`. No token is in that answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub host: String,
    pub login: String,
    pub ok: bool,
    pub active: bool,
    pub store: Store,
    pub error: Option<String>,
}

fn store_of(source: &str) -> Store {
    match source {
        "keyring" => Store::Keyring,
        s if s.ends_with("TOKEN") => Store::Environment(s.to_string()),
        s => Store::PlainText(s.to_string()),
    }
}

/// The github.com accounts in one answer, the active one first.
pub fn parse_status(bytes: &[u8]) -> Result<Vec<Status>, GitError> {
    #[derive(Deserialize)]
    struct Root {
        #[serde(default)]
        hosts: std::collections::HashMap<String, Vec<Acct>>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Acct {
        #[serde(default)]
        state: String,
        #[serde(default)]
        active: bool,
        #[serde(default)]
        login: String,
        #[serde(default)]
        token_source: String,
        #[serde(default)]
        error: String,
    }
    let r: Root = serde_json::from_slice(bytes).map_err(|e| GitError::Parse {
        what: "gh auth status",
        detail: e.to_string(),
    })?;
    let mut out: Vec<Status> = r
        .hosts
        .get("github.com")
        .into_iter()
        .flatten()
        .map(|a| Status {
            host: "github.com".into(),
            login: a.login.clone(),
            ok: a.state == "success",
            active: a.active,
            store: store_of(&a.token_source),
            error: (!a.error.is_empty()).then(|| a.error.clone()),
        })
        .collect();
    out.sort_by_key(|s| !s.active);
    Ok(out)
}

/// What the check found, worst first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finding {
    /// No account in that gh folder.
    NotSignedIn,
    /// gh reported a problem with the sign-in.
    Error(String),
    /// Signed in, but not as the account this repository chose.
    UnexpectedAccount { expected: String, found: String },
    /// The token is in a plain text file.
    PlainText(String),
    /// A token from the environment wins over the stored one.
    FromEnvironment(String),
}

/// The findings for the active account against the login this repository expects (if any).
pub fn findings(list: &[Status], expected: Option<&str>) -> Vec<Finding> {
    let Some(a) = list.first() else {
        return vec![Finding::NotSignedIn];
    };
    let mut out = Vec::new();
    if !a.ok {
        out.push(Finding::Error(
            a.error.clone().unwrap_or_else(|| "sign-in failed".into()),
        ));
    }
    if let Some(e) = expected
        && !e.eq_ignore_ascii_case(&a.login)
    {
        out.push(Finding::UnexpectedAccount {
            expected: e.to_string(),
            found: a.login.clone(),
        });
    }
    match &a.store {
        Store::PlainText(p) => out.push(Finding::PlainText(p.clone())),
        Store::Environment(n) => out.push(Finding::FromEnvironment(n.clone())),
        Store::Keyring => {}
    }
    out
}

/// Reads the sign-in of one gh folder (`None`: the user's own).
pub async fn check(
    gh: &Path,
    log: &CommandLog,
    config_dir: Option<&Path>,
) -> Result<Vec<Status>, GitError> {
    let r = accounts::runner_in(gh, &std::env::temp_dir(), log.clone(), config_dir);
    // With --json gh exits 0 even when a sign-in is broken; 1 is accepted for older ones.
    let out = r
        .run_accepting_with_input_async(
            v(&[
                "auth",
                "status",
                "--hostname",
                "github.com",
                "--json",
                "hosts",
            ]),
            Mode::Background,
            None,
            &[0, 1],
        )
        .await?;
    parse_status(&out)
}

fn v(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeGh;
    use super::*;
    use crate::git::Wait as _;
    use crate::git::repo::testutil;

    #[test]
    fn install_runs_without_a_password_only_where_it_can() {
        let w = install_argv(Os::Windows).unwrap();
        assert_eq!(w.join(" "), install_commands(Os::Windows)[0].1);
        assert_eq!(
            install_argv(Os::Macos).unwrap().join(" "),
            "brew install gh"
        );
        assert_eq!(install_argv(Os::Linux), None);
    }

    const KEYRING: &str = include_str!("fixtures/auth-status-token-keyring.json");
    const PLAIN: &str = include_str!("fixtures/auth-status-token-plain.json");

    #[test]
    fn token_login_answers_host_and_protocol_and_never_takes_a_token() {
        let a = login_args(Method::Token);
        assert_eq!(
            a.join(" "),
            "auth login --hostname github.com --git-protocol https"
        );
        assert!(!a.iter().any(|x| x.contains("token") || x == "--web"));
        assert!(login_args(Method::Browser).contains(&"--web".to_string()));
    }

    #[test]
    fn install_commands_put_this_os_first() {
        let w = install_commands(Os::current("windows"));
        assert_eq!(w[0].1, "winget install --id GitHub.cli --source winget");
        assert_eq!(w.len(), 3);
        assert_eq!(install_commands(Os::Macos)[0].0, "macOS");
        assert_eq!(install_commands(Os::current("freebsd"))[0].0, "Linux");
    }

    #[test]
    fn helper_is_quoted_for_sh_and_local_only() {
        let h = helper_value(
            Path::new(r"C:\Program Files\GitHub CLI\gh.exe"),
            Path::new(r"C:\Users\o'neil\data\gh-accounts\1"),
        );
        assert_eq!(
            h,
            r#"!D='C:/Users/o'\''neil/data/gh-accounts/1'; grep -qs '^github[.]com:' "$D/hosts.yml" && GH_CONFIG_DIR="$D" 'C:/Program Files/GitHub CLI/gh.exe' auth git-credential"#
        );
        let args = helper_args(Path::new("gh"), Path::new("/d/1"));
        for a in &args {
            assert_eq!(a[1], "--local");
            assert!(!a.iter().any(|x| x == "--global" || x == "--system"));
        }
        assert_eq!(args[1].last().unwrap(), "");
        assert!(helper_is_set(
            &format!("\n{}\n", helper_value(Path::new("gh"), Path::new("/d/1"))),
            Path::new("gh"),
            Path::new("/d/1")
        ));
        assert!(!helper_is_set("", Path::new("gh"), Path::new("/d/1")));
    }

    #[test]
    fn status_reads_login_and_where_the_token_is() {
        let k = parse_status(KEYRING.as_bytes()).unwrap();
        assert_eq!(k.len(), 1);
        assert_eq!(k[0].login, "octo-dev");
        assert_eq!(k[0].store, Store::Keyring);
        assert!(findings(&k, Some("Octo-Dev")).is_empty());
        let p = parse_status(PLAIN.as_bytes()).unwrap();
        assert!(matches!(p[0].store, Store::PlainText(ref s) if s.ends_with("hosts.yml")));
        let f = findings(&p, Some("octo-dev"));
        assert!(f.contains(&Finding::UnexpectedAccount {
            expected: "octo-dev".into(),
            found: "someone".into()
        }));
        assert!(f.iter().any(|x| matches!(x, Finding::PlainText(_))));
        assert_eq!(findings(&[], None), vec![Finding::NotSignedIn]);
        assert!(parse_status(b"nope").is_err());
        let env = r#"{"hosts":{"github.com":[{"state":"error","active":true,"login":"x",
            "tokenSource":"GH_TOKEN","error":"bad credentials"}]}}"#;
        let e = findings(&parse_status(env.as_bytes()).unwrap(), None);
        assert_eq!(
            e,
            vec![
                Finding::Error("bad credentials".into()),
                Finding::FromEnvironment("GH_TOKEN".into())
            ]
        );
    }

    #[test]
    fn check_runs_status_in_the_account_folder() {
        let f = FakeGh::new();
        f.answer("auth-status", KEYRING);
        let log = CommandLog::default();
        let got = check(&f.program, &log, Some(Path::new("/d/7")))
            .wait()
            .unwrap();
        assert_eq!(got[0].login, "octo-dev");
        assert_eq!(
            f.calls()[0],
            "auth status --hostname github.com --json hosts"
        );
        assert!(f.config_dirs()[0].ends_with("7"));
    }

    #[test]
    fn a_pasted_token_goes_to_stdin_and_never_into_the_log() {
        let f = FakeGh::new();
        f.answer("auth-login", "");
        let log = CommandLog::default();
        let d = tempfile::tempdir().unwrap();
        let secret = "github_pat_11SECRETSECRETSECRET".to_string();
        paste_login(
            &f.program,
            &log,
            &d.path().join("1"),
            format!("  {secret}\n"),
        )
        .wait()
        .unwrap();
        let entries = log.snapshot();
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert!(
            e.display
                .ends_with("auth login --hostname github.com --git-protocol https --with-token")
        );
        assert!(!e.display.contains("SECRET") && !e.stderr.contains("SECRET"));
        assert!(!f.calls()[0].contains("SECRET"));
        assert!(
            paste_login(&f.program, &log, d.path(), "  ".into())
                .wait()
                .is_err()
        );
        assert_eq!(log.len(), 1, "an empty token runs nothing");
    }

    /// The helper really runs through git's `sh` (Git for Windows too) with the folder set: a
    /// stand-in gh script answers `git credential fill` with the folder it was given.
    #[test]
    fn git_asks_the_account_folder_through_the_local_helper() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("r");
        std::fs::create_dir(&dir).unwrap();
        testutil::init(&dir);
        let tools = d.path().join("tool dir");
        std::fs::create_dir(&tools).unwrap();
        let gh = tools.join("fake-gh");
        std::fs::write(
            &gh,
            "#!/bin/sh\n[ \"$1 $2 $3\" = 'auth git-credential get' ] || exit 3\ncat >/dev/null\necho username=fake\necho \"password=dir:$GH_CONFIG_DIR\"\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            crate::git::repo::testutil::make_executable(&gh);
        }
        let acct = d.path().join("gh-accounts").join("1");
        let repo = testutil::user_repo(&dir);
        // An inherited helper must not be asked first: the empty entry resets it.
        let mut git = repo.git.clone();
        git.env.push(("GIT_CONFIG_COUNT".into(), "1".into()));
        git.env
            .push(("GIT_CONFIG_KEY_0".into(), "credential.helper".into()));
        git.env.push((
            "GIT_CONFIG_VALUE_0".into(),
            "!echo password=inherited; :".into(),
        ));
        use_account_for_git(&git, &gh, &acct).wait().unwrap();
        use_account_for_git(&git, &gh, &acct).wait().unwrap();
        let helpers = local_helpers(&git).wait();
        assert_eq!(helpers.lines().count(), 2, "{helpers}");
        assert!(helper_is_set(&helpers, &gh, &acct));
        let ask = || {
            git.run_with_input(
                v(&["credential", "fill"]),
                Mode::Background,
                Some(b"protocol=https\nhost=github.com\npath=o/r.git\n\n"),
            )
        };
        // No sign-in in the folder: gh is never asked, so no credential (and no fallback to
        // another account's token in the system store).
        let gave = |r: Result<Vec<u8>, GitError>| {
            r.is_ok_and(|o| String::from_utf8_lossy(&o).contains("password="))
        };
        assert!(!gave(ask()), "an empty folder gives no credential");
        std::fs::create_dir_all(&acct).unwrap();
        std::fs::write(acct.join("hosts.yml"), "other.example:\n    user: x\n").unwrap();
        assert!(!gave(ask()), "a sign-in to another host is not enough");
        std::fs::write(
            acct.join("hosts.yml"),
            "github.com:\n    users:\n        fake:\n    git_protocol: https\n    user: fake\n",
        )
        .unwrap();
        let out = git
            .run_with_input(
                v(&["credential", "fill"]),
                Mode::Background,
                Some(b"protocol=https\nhost=github.com\npath=o/r.git\n\n"),
            )
            .unwrap();
        let out = String::from_utf8_lossy(&out);
        let want = acct.to_string_lossy().replace('\\', "/");
        assert!(out.contains("username=fake"), "{out}");
        assert!(out.contains(&format!("password=dir:{want}")), "{out}");
        let cfg = std::fs::read_to_string(dir.join(".git").join("config")).unwrap();
        assert!(cfg.contains("auth git-credential"), "{cfg}");
    }
}
