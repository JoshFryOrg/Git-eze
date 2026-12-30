//! The Accounts page in Settings: every GitHub (gh) account with its state, how git signs in
//! (its credential helpers, and whether it uses gh for github.com), and the commands behind each
//! button, for this OS, so the user can also run them by hand. The app never reads or stores a
//! token: it reads `gh auth status --json hosts` (logins and states only) and `git config`, and it
//! signs in only by opening a terminal for gh's or Git Credential Manager's own flow.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::accounts;
use crate::git::{CommandLog, GitError, Mode, Runner};

/// One github.com account as gh reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountStatus {
    pub login: String,
    pub state: SigninState,
    /// The account gh uses in this config folder.
    pub active: bool,
    /// The gh config folder (`None`: the user's own).
    pub config_dir: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SigninState {
    SignedIn,
    /// gh has the account but its sign-in no longer works (an expired or revoked token): sign in
    /// again.
    Expired,
}

/// Every github.com account in one `gh auth status --json hosts` answer, with its state, the
/// active one first.
pub fn parse_statuses(
    bytes: &[u8],
    config_dir: Option<&Path>,
) -> Result<Vec<AccountStatus>, GitError> {
    #[derive(Deserialize)]
    struct Status {
        #[serde(default)]
        hosts: std::collections::HashMap<String, Vec<Acct>>,
    }
    #[derive(Deserialize)]
    struct Acct {
        #[serde(default)]
        state: String,
        #[serde(default)]
        active: bool,
        #[serde(default)]
        login: String,
    }
    let s: Status = serde_json::from_slice(bytes).map_err(|e| GitError::Parse {
        what: "gh auth status",
        detail: e.to_string(),
    })?;
    let mut list: Vec<AccountStatus> = s
        .hosts
        .get("github.com")
        .map(|a| {
            a.iter()
                .filter(|a| !a.login.is_empty())
                .map(|a| AccountStatus {
                    login: a.login.clone(),
                    state: if a.state == "success" {
                        SigninState::SignedIn
                    } else {
                        SigninState::Expired
                    },
                    active: a.active,
                    config_dir: config_dir.map(Path::to_path_buf),
                })
                .collect()
        })
        .unwrap_or_default();
    list.sort_by_key(|a| !a.active);
    Ok(list)
}

/// `gh auth logout` for one account (its token is removed by gh itself).
pub fn logout_args(login: &str) -> Vec<String> {
    v(&[
        "auth",
        "logout",
        "--hostname",
        "github.com",
        "--user",
        login,
    ])
}

/// `git config --get-all <key>` for the credential helpers.
pub fn helper_args(key: &str) -> Vec<String> {
    v(&["config", "--get-all", key])
}

pub const HELPER_KEY: &str = "credential.helper";
pub const GITHUB_HELPER_KEY: &str = "credential.https://github.com.helper";

/// What git asks for a github.com sign-in over https, outside any one repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitWay {
    CredentialManager,
    /// GitHub's own program, with the account active in the user's own gh config.
    Gh,
    Keychain,
    /// A helper the app has no name for. Never shown as written: one can hold a password.
    Other,
    Nothing,
}

/// Reads git's answers for [`HELPER_KEY`] and [`GITHUB_HELPER_KEY`]. Git asks its helpers in
/// order, and an empty one drops those before it (how `gh auth setup-git` takes over).
pub fn git_way(helpers: &[u8], github: &[u8]) -> GitWay {
    let (all, own) = (
        String::from_utf8_lossy(helpers),
        String::from_utf8_lossy(github),
    );
    let mut asked: Vec<&str> = Vec::new();
    for h in all.lines().chain(own.lines()).map(str::trim) {
        if h.is_empty() {
            asked.clear();
        } else {
            asked.push(h);
        }
    }
    match asked.first() {
        None => GitWay::Nothing,
        Some(h) if h.ends_with("auth git-credential") => GitWay::Gh,
        Some(h) if h.starts_with("manager") || h.contains("credential-manager") => {
            GitWay::CredentialManager
        }
        Some(h) if h.contains("osxkeychain") => GitWay::Keychain,
        Some(_) => GitWay::Other,
    }
}

/// The account every repository without one of its own uses: as `accounts::shown_account` picks it.
pub fn default_account(list: &[AccountStatus]) -> Option<&AccountStatus> {
    list.iter()
        .find(|a| a.config_dir.is_none())
        .or_else(|| list.first())
}

/// Every github.com account across the user's own gh config and the app's folders, with its
/// state. A folder gh cannot read adds nothing.
pub async fn statuses(
    program: &Path,
    log: &CommandLog,
    data_dir: Option<&Path>,
) -> Vec<AccountStatus> {
    let cwd = std::env::temp_dir();
    let mut dirs: Vec<Option<PathBuf>> = vec![None];
    if let Some(d) = data_dir {
        dirs.extend(accounts::managed_dirs(d).into_iter().map(Some));
    }
    crate::offload::join_all(dirs.into_iter().map(|d| {
        let r = accounts::runner_in(program, &cwd, log.clone(), d.as_deref());
        async move {
            // gh exits 1 when an account's sign-in is broken, still printing the JSON.
            r.run_accepting_async(super::args::auth_status(), Mode::Background, &[0, 1])
                .await
                .ok()
                .and_then(|out| parse_statuses(&out, d.as_deref()).ok())
                .unwrap_or_default()
        }
    }))
    .await
    .into_iter()
    .flatten()
    .collect()
}

/// Signs `login` out of the gh config folder it lives in.
pub async fn sign_out(
    program: &Path,
    log: &CommandLog,
    login: &str,
    config_dir: Option<&Path>,
) -> Result<(), GitError> {
    let r = accounts::runner_in(program, &std::env::temp_dir(), log.clone(), config_dir);
    r.run_async(logout_args(login), Mode::User)
        .await
        .map(|_| ())
}

/// How git signs in, from the user's global and system config.
pub async fn read_git_signin(git: &Path, log: &CommandLog) -> GitWay {
    let r = Runner::new(git, std::env::temp_dir(), log.clone());
    // `--get-all` exits 1 when the key is not set.
    let get = |key: &str| r.run_accepting_async(helper_args(key), Mode::Background, &[0, 1]);
    let (helpers, github) = smol::future::zip(get(HELPER_KEY), get(GITHUB_HELPER_KEY)).await;
    git_way(&helpers.unwrap_or_default(), &github.unwrap_or_default())
}

fn v(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeGh;
    use super::*;
    use crate::git::Wait as _;

    const MIXED: &str = r#"{"hosts":{"github.com":[
        {"state":"error","active":false,"host":"github.com","login":"old","tokenSource":"keyring","error":"token expired"},
        {"state":"success","active":true,"host":"github.com","login":"me","tokenSource":"keyring","gitProtocol":"https"}
    ]}}"#;

    #[test]
    fn statuses_read_state_and_put_the_active_account_first() {
        let list = parse_statuses(MIXED.as_bytes(), None).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].login, "me");
        assert_eq!(list[0].state, SigninState::SignedIn);
        assert_eq!(list[1].state, SigninState::Expired);
        assert!(parse_statuses(b"{}", None).unwrap().is_empty());
        assert!(parse_statuses(b"not json", None).is_err());
    }

    #[test]
    fn command_builders_per_os() {
        assert_eq!(
            logout_args("me").join(" "),
            "auth logout --hostname github.com --user me"
        );
    }

    #[test]
    fn the_first_helper_git_asks_is_the_one_named() {
        let gh = b"\n!'C:/gh.exe' auth git-credential\n";
        assert_eq!(git_way(b"manager\n", b""), GitWay::CredentialManager);
        assert_eq!(git_way(b"manager\n", gh), GitWay::Gh, "gh took over");
        let added = &gh[1..];
        assert_eq!(git_way(b"manager\n", added), GitWay::CredentialManager);
        assert_eq!(git_way(b"", added), GitWay::Gh);
        assert_eq!(git_way(b"osxkeychain\n", b""), GitWay::Keychain);
        assert_eq!(
            git_way(b"!f() { echo password=x; }; f\n", b""),
            GitWay::Other
        );
        assert_eq!(git_way(b"", b""), GitWay::Nothing);
    }

    #[test]
    fn the_default_account_is_the_active_one_of_the_users_own_config() {
        let mut list = parse_statuses(MIXED.as_bytes(), Some(Path::new("/app/1"))).unwrap();
        assert_eq!(default_account(&list).unwrap().login, "me");
        let mut own = list[1].clone();
        own.config_dir = None;
        list.push(own);
        assert_eq!(default_account(&list).unwrap().login, "old");
        assert_eq!(default_account(&[]), None);
    }

    #[test]
    fn fake_gh_flows_list_and_sign_out() {
        let f = FakeGh::new();
        f.answer("auth-status", MIXED);
        f.answer("auth-logout", "");
        let log = CommandLog::default();
        let list = statuses(&f.program, &log, None).wait();
        assert_eq!(list.len(), 2);
        sign_out(&f.program, &log, "old", None).wait().unwrap();
        let calls = f.calls();
        assert!(calls[0].starts_with("auth status"));
        assert_eq!(calls[1], "auth logout --hostname github.com --user old");
    }
}
