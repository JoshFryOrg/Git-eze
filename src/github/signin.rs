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

/// `gh auth setup-git`: makes git ask gh for github.com passwords.
pub fn setup_git_args() -> Vec<String> {
    v(&["auth", "setup-git", "--hostname", "github.com"])
}

/// What `gh auth setup-git` writes to the user's global git config, shown in its confirmation
/// (gh's own behaviour: an empty helper resets any earlier one for the host, then gh's).
pub fn setup_git_changes(gh: &Path) -> Vec<String> {
    let helper = format!("!{} auth git-credential", gh.display());
    ["github.com", "gist.github.com"]
        .iter()
        .flat_map(|host| {
            [
                format!("credential.https://{host}.helper = (empty, resets earlier helpers)"),
                format!("credential.https://{host}.helper = {helper}"),
            ]
        })
        .collect()
}

/// `git config --get-all <key>` for the credential helpers.
pub fn helper_args(key: &str) -> Vec<String> {
    v(&["config", "--get-all", key])
}

pub const HELPER_KEY: &str = "credential.helper";
pub const GITHUB_HELPER_KEY: &str = "credential.https://github.com.helper";

/// How git signs in: its helpers, whether github.com goes through gh, and whether Git Credential
/// Manager is the helper (so it can sign in to other hosts).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitSignin {
    pub helpers: Vec<String>,
    pub github_helpers: Vec<String>,
}

impl GitSignin {
    pub fn from_output(helpers: &[u8], github: &[u8]) -> Self {
        let lines = |b: &[u8]| {
            String::from_utf8_lossy(b)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect()
        };
        Self {
            helpers: lines(helpers),
            github_helpers: lines(github),
        }
    }

    /// git asks gh for github.com passwords (`gh auth setup-git` was run).
    pub fn uses_gh(&self) -> bool {
        self.github_helpers
            .iter()
            .any(|h| h.contains("auth git-credential"))
    }

    /// Git Credential Manager is a helper (`manager`, `manager-core` or its full path).
    pub fn has_gcm(&self) -> bool {
        self.helpers.iter().chain(&self.github_helpers).any(|h| {
            let h = h.to_ascii_lowercase();
            h == "manager" || h == "manager-core" || h.contains("credential-manager")
        })
    }
}

/// Git Credential Manager's sign-in for a GitHub host (github.com or GitHub Enterprise), in its
/// own window or browser flow.
pub fn gcm_login_args(url: &str) -> Vec<String> {
    v(&["credential-manager", "github", "login", "--url", url])
}

/// What each Accounts button does, for its "Do it yourself" panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    SignIn,
    AddAccount,
    SignOut,
    GitUsesGh,
    OtherHost,
}

/// The exact commands for `action` on `os`, to copy and run in a terminal.
pub fn diy_commands(os: &str, action: Action, gh: &Path, extra_dir: &Path) -> Vec<String> {
    let gh_s = gh.display().to_string();
    match action {
        Action::SignIn => vec![format!("{gh_s} {}", accounts::login_args().join(" "))],
        Action::AddAccount => vec![accounts::login_command_text(os, gh, extra_dir)],
        Action::SignOut => vec![format!(
            "{gh_s} auth logout --hostname github.com --user <login>"
        )],
        Action::GitUsesGh => vec![format!("{gh_s} {}", setup_git_args().join(" "))],
        Action::OtherHost => vec![
            "git credential-manager github login --url https://<host>".into(),
            if os == "windows" {
                "(Git Credential Manager comes with Git for Windows; for other hosts, the first git fetch or push asks for your sign-in)".into()
            } else {
                "(install Git Credential Manager from https://github.com/git-ecosystem/git-credential-manager; for other hosts, the first git fetch or push asks for your sign-in)".into()
            },
        ],
    }
}

/// Every github.com account across the user's own gh config and the app's folders, with its
/// state. A folder gh cannot read adds nothing.
pub fn statuses(program: &Path, log: &CommandLog, data_dir: Option<&Path>) -> Vec<AccountStatus> {
    let cwd = std::env::temp_dir();
    let mut dirs: Vec<Option<PathBuf>> = vec![None];
    if let Some(d) = data_dir {
        dirs.extend(accounts::managed_dirs(d).into_iter().map(Some));
    }
    dirs.into_iter()
        .flat_map(|d| {
            let r = accounts::runner_in(program, &cwd, log.clone(), d.as_deref());
            // gh exits 1 when an account's sign-in is broken, still printing the JSON.
            r.run_accepting(super::args::auth_status(), Mode::Background, None, &[0, 1])
                .ok()
                .and_then(|out| parse_statuses(&out, d.as_deref()).ok())
                .unwrap_or_default()
        })
        .collect()
}

/// Signs `login` out of the gh config folder it lives in.
pub fn sign_out(
    program: &Path,
    log: &CommandLog,
    login: &str,
    config_dir: Option<&Path>,
) -> Result<(), GitError> {
    let r = accounts::runner_in(program, &std::env::temp_dir(), log.clone(), config_dir);
    r.run(logout_args(login), Mode::User).map(|_| ())
}

/// Runs `gh auth setup-git` (the user confirmed the global config change first).
pub fn use_gh_for_git(program: &Path, log: &CommandLog) -> Result<(), GitError> {
    let r = accounts::runner_in(program, &std::env::temp_dir(), log.clone(), None);
    r.run(setup_git_args(), Mode::User).map(|_| ())
}

/// How git signs in, from the user's global and system config.
pub fn read_git_signin(git: &Path, log: &CommandLog) -> GitSignin {
    let r = Runner::new(git, std::env::temp_dir(), log.clone());
    // `--get-all` exits 1 when the key is not set.
    let get = |key: &str| {
        r.run_accepting(helper_args(key), Mode::Background, None, &[0, 1])
            .unwrap_or_default()
    };
    GitSignin::from_output(&get(HELPER_KEY), &get(GITHUB_HELPER_KEY))
}

/// Opens a terminal running Git Credential Manager's GitHub sign-in for `url`.
pub fn start_gcm_login(git: &Path, url: &str, log: &CommandLog) -> Result<(), GitError> {
    let mut argv = vec![git.display().to_string()];
    argv.extend(gcm_login_args(url));
    accounts::start_in_terminal(&argv, None, log)
}

fn v(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeGh;
    use super::*;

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
        assert_eq!(
            setup_git_args().join(" "),
            "auth setup-git --hostname github.com"
        );
        let changes = setup_git_changes(Path::new("gh"));
        assert!(
            changes
                .iter()
                .any(|c| c.ends_with("= !gh auth git-credential"))
        );
        assert_eq!(changes.len(), 4);
        let dir = Path::new("/data/gh-accounts/2");
        let win = diy_commands("windows", Action::AddAccount, Path::new("gh"), dir);
        assert!(win[0].starts_with("set GH_CONFIG_DIR="));
        let mac = diy_commands("macos", Action::AddAccount, Path::new("gh"), dir);
        assert!(mac[0].starts_with("GH_CONFIG_DIR='/data/gh-accounts/2'"));
        let sign = diy_commands("linux", Action::SignIn, Path::new("gh"), dir);
        assert!(sign[0].contains("auth login --hostname github.com --web"));
        assert_eq!(
            gcm_login_args("https://ghe.example.com").join(" "),
            "credential-manager github login --url https://ghe.example.com"
        );
    }

    #[test]
    fn git_signin_sees_gh_and_credential_manager() {
        let g = GitSignin::from_output(b"manager\n", b"\n!'C:/gh.exe' auth git-credential\n");
        assert!(g.uses_gh());
        assert!(g.has_gcm());
        let none = GitSignin::from_output(b"store\n", b"");
        assert!(!none.uses_gh() && !none.has_gcm());
    }

    #[test]
    fn fake_gh_flows_list_sign_out_and_set_up_git() {
        let f = FakeGh::new();
        f.answer("auth-status", MIXED);
        f.answer("auth-logout", "");
        f.answer("auth-setup-git", "");
        let log = CommandLog::default();
        let list = statuses(&f.program, &log, None);
        assert_eq!(list.len(), 2);
        sign_out(&f.program, &log, "old", None).unwrap();
        use_gh_for_git(&f.program, &log).unwrap();
        let calls = f.calls();
        assert!(calls[0].starts_with("auth status"));
        assert_eq!(calls[1], "auth logout --hostname github.com --user old");
        assert_eq!(calls[2], "auth setup-git --hostname github.com");
    }
}
