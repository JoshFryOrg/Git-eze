//! GitHub accounts per repository (phase 13d, D15). The user's own gh config folder holds their
//! usual sign-in; each extra account lives in a gh config folder of its own under the app's data
//! folder (`gh-accounts/<n>`), handed to gh as `GH_CONFIG_DIR`. gh keeps the token in the system
//! credential store as always: the app only ever reads logins (`gh auth status --json hosts`,
//! never `--show-token`), never switches the account the user's terminals use, and signs in only
//! by starting `gh auth login` for the user to finish in gh's own browser flow.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{args, runner};
use crate::git::{CommandLog, GitError, Mode, Runner};

/// The environment variable gh reads its config folder from (`gh help environment`).
pub const CONFIG_DIR_ENV: &str = "GH_CONFIG_DIR";

/// The folder, under the app's data folder, that holds the app-managed gh config folders.
pub const ACCOUNTS_DIR: &str = "gh-accounts";

/// One signed-in github.com account and the gh config folder it lives in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub login: String,
    /// `None`: the user's own gh config (what their terminals use). `Some`: an app-managed folder.
    pub config_dir: Option<PathBuf>,
}

/// Every login with a working sign-in to github.com in one `gh auth status --json hosts` answer,
/// the active one first. Only logins are read.
pub fn parse_logins(bytes: &[u8]) -> Result<Vec<String>, GitError> {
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
    let mut list: Vec<&Acct> = s
        .hosts
        .get("github.com")
        .map(|a| {
            a.iter()
                .filter(|a| a.state == "success" && !a.login.is_empty())
                .collect()
        })
        .unwrap_or_default();
    list.sort_by_key(|a| !a.active);
    Ok(list.into_iter().map(|a| a.login.clone()).collect())
}

/// Joins the answers of each config folder into one list: the user's own folder first, then the
/// app's folders in order; a login already listed is not repeated (the first folder that has it
/// wins, so the user's own config is preferred).
pub fn merge(per_dir: Vec<(Option<PathBuf>, Vec<String>)>) -> Vec<Account> {
    let mut out: Vec<Account> = Vec::new();
    for (dir, logins) in per_dir {
        for login in logins {
            if !out.iter().any(|a| a.login.eq_ignore_ascii_case(&login)) {
                out.push(Account {
                    login,
                    config_dir: dir.clone(),
                });
            }
        }
    }
    out
}

/// The app-managed gh config folders under `data_dir`, sorted by name.
pub fn managed_dirs(data_dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(data_dir.join(ACCOUNTS_DIR))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    dirs
}

/// A fresh, unused folder for one more account: `gh-accounts/<n>` with the next free number.
pub fn next_dir(data_dir: &Path) -> PathBuf {
    let base = data_dir.join(ACCOUNTS_DIR);
    (1u32..)
        .map(|n| base.join(n.to_string()))
        .find(|p| !p.exists())
        .expect("a free number")
}

/// A gh runner that uses `config_dir` (when given) instead of the user's own gh config.
pub fn runner_in(
    program: impl Into<PathBuf>,
    dir: &Path,
    log: CommandLog,
    config_dir: Option<&Path>,
) -> Runner {
    let mut r = runner(program, dir, log);
    if let Some(c) = config_dir {
        r.env
            .push((CONFIG_DIR_ENV.into(), c.as_os_str().to_owned()));
    }
    r
}

/// Every github.com account gh is signed in to, across the user's own config and the app's
/// folders. A folder whose read fails (gh missing, a half-finished sign-in) adds nothing.
pub fn list(program: &Path, log: &CommandLog, data_dir: Option<&Path>) -> Vec<Account> {
    let cwd = std::env::temp_dir();
    let mut dirs: Vec<Option<PathBuf>> = vec![None];
    if let Some(d) = data_dir {
        dirs.extend(managed_dirs(d).into_iter().map(Some));
    }
    let per_dir = dirs
        .into_iter()
        .map(|d| {
            let r = runner_in(program, &cwd, log.clone(), d.as_deref());
            let logins = r
                .run(args::auth_status(), Mode::Background)
                .ok()
                .and_then(|out| parse_logins(&out).ok())
                .unwrap_or_default();
            (d, logins)
        })
        .collect();
    merge(per_dir)
}

/// `gh auth login` for one more account, in gh's browser flow, https for git. No token passes
/// through the app: gh stores it in the system credential store itself.
pub fn login_args() -> Vec<String> {
    [
        "auth",
        "login",
        "--hostname",
        "github.com",
        "--web",
        "--git-protocol",
        "https",
        "--skip-ssh-key",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// How to show `gh auth login` to the user in a terminal window of its own, so they can follow
/// gh's one-time code and browser steps: a program and its arguments (no shell string), with
/// `GH_CONFIG_DIR` passed in the environment by the caller. `None` where the app knows no
/// terminal to open; the command is then shown to copy ([`login_command_text`]).
pub fn terminal_launch(os: &str, gh: &Path) -> Option<(PathBuf, Vec<String>)> {
    let gh = gh.to_string_lossy().into_owned();
    match os {
        // `start` opens a new console window that inherits our environment.
        "windows" => {
            let mut a = vec![
                "/c".to_string(),
                "start".into(),
                "RustyGit: gh auth login".into(),
                gh,
            ];
            a.extend(login_args());
            Some(("cmd".into(), a))
        }
        "linux" | "freebsd" => {
            let mut a = vec!["-e".to_string(), gh];
            a.extend(login_args());
            Some(("x-terminal-emulator".into(), a))
        }
        _ => None,
    }
}

/// The command for the user to run themselves, shown beside the button.
pub fn login_command_text(os: &str, gh: &Path, config_dir: &Path) -> String {
    let dir = config_dir.display();
    let cmd = format!("{} {}", gh.display(), login_args().join(" "));
    if os == "windows" {
        format!("set GH_CONFIG_DIR={dir}&& {cmd}")
    } else {
        format!("GH_CONFIG_DIR='{dir}' {cmd}")
    }
}

/// Opens a terminal running `gh auth login` against `config_dir` (created first). Logged through
/// a [`Runner`] like every other command; returns once the terminal has been started.
pub fn start_login(gh: &Path, config_dir: &Path, log: &CommandLog) -> Result<(), GitError> {
    std::fs::create_dir_all(config_dir).map_err(|e| GitError::Other(e.to_string()))?;
    let (program, args) = terminal_launch(std::env::consts::OS, gh)
        .ok_or_else(|| GitError::Other(login_command_text(std::env::consts::OS, gh, config_dir)))?;
    let mut r = Runner::new(program, std::env::temp_dir(), log.clone());
    r.env
        .push((CONFIG_DIR_ENV.into(), config_dir.as_os_str().to_owned()));
    r.run(args, Mode::User).map(|_| ())
}

/// The folder gh uses for a repository, from what is saved for it: `None` (the user's own gh
/// config) unless an account in an app folder was chosen.
pub fn config_dir_for(prefs: &crate::app::settings::RepoPrefs) -> Option<PathBuf> {
    prefs.gh_account.as_ref().and_then(|a| a.config_dir.clone())
}

/// Whether the account picker is worth showing: only when there is a choice to make, or a choice
/// was already made (so it can be undone).
pub fn show_picker(accounts: &[Account], chosen: bool) -> bool {
    accounts.len() > 1 || chosen
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeGh;
    use super::*;

    const TWO: &str = r#"{"hosts":{"github.com":[
        {"state":"success","active":false,"login":"work","host":"github.com"},
        {"state":"success","active":true,"login":"me","host":"github.com"},
        {"state":"error","active":false,"login":"broken","host":"github.com"}],
        "ghe.example.com":[{"state":"success","active":true,"login":"other"}]}}"#;

    #[test]
    fn logins_are_github_com_working_ones_active_first() {
        assert_eq!(parse_logins(TWO.as_bytes()).unwrap(), vec!["me", "work"]);
        assert!(parse_logins(br#"{"hosts":{}}"#).unwrap().is_empty());
        assert!(parse_logins(b"nope").is_err());
    }

    #[test]
    fn merge_keeps_the_first_folder_for_a_login() {
        let a = PathBuf::from("a");
        let got = merge(vec![
            (None, vec!["me".into()]),
            (Some(a.clone()), vec!["Me".into(), "work".into()]),
            (Some("b".into()), vec![]),
        ]);
        assert_eq!(
            got,
            vec![
                Account {
                    login: "me".into(),
                    config_dir: None
                },
                Account {
                    login: "work".into(),
                    config_dir: Some(a)
                },
            ]
        );
    }

    #[test]
    fn picker_shows_only_with_a_choice() {
        let one = vec![Account {
            login: "me".into(),
            config_dir: None,
        }];
        assert!(!show_picker(&one, false));
        assert!(show_picker(&one, true));
        assert!(!show_picker(&[], false));
    }

    #[test]
    fn folders_are_numbered_and_listed() {
        let d = tempfile::tempdir().unwrap();
        assert!(managed_dirs(d.path()).is_empty());
        let one = next_dir(d.path());
        assert!(one.ends_with("gh-accounts/1") || one.ends_with("gh-accounts\\1"));
        std::fs::create_dir_all(&one).unwrap();
        let two = next_dir(d.path());
        assert!(two.ends_with("2"));
        assert_eq!(managed_dirs(d.path()), vec![one]);
    }

    #[test]
    fn config_dir_comes_only_from_a_chosen_app_folder() {
        use crate::app::settings::{GhAccount, RepoPrefs};
        let mut p = RepoPrefs::default();
        assert_eq!(config_dir_for(&p), None);
        p.gh_account = Some(GhAccount {
            login: "me".into(),
            config_dir: None,
        });
        assert_eq!(config_dir_for(&p), None);
        p.gh_account = Some(GhAccount {
            login: "work".into(),
            config_dir: Some("x".into()),
        });
        assert_eq!(config_dir_for(&p), Some(PathBuf::from("x")));
    }

    #[test]
    fn login_never_takes_a_token_and_opens_a_terminal() {
        let a = login_args();
        assert!(a.contains(&"--web".to_string()));
        assert!(!a.iter().any(|x| x.contains("token")));
        let (p, args) = terminal_launch("windows", Path::new("gh")).unwrap();
        assert_eq!(p, PathBuf::from("cmd"));
        assert_eq!(
            &args[..4],
            &["/c", "start", "RustyGit: gh auth login", "gh"]
        );
        assert_eq!(&args[4..], &a[..]);
        assert!(terminal_launch("linux", Path::new("gh")).is_some());
        assert!(terminal_launch("macos", Path::new("gh")).is_none());
        let t = login_command_text("macos", Path::new("gh"), Path::new("/d/1"));
        assert_eq!(
            t,
            "GH_CONFIG_DIR='/d/1' gh auth login --hostname github.com --web --git-protocol https --skip-ssh-key"
        );
    }

    #[test]
    fn listing_reads_every_folder_with_its_config_dir() {
        let f = FakeGh::new();
        f.answer("auth-status", TWO);
        let data = tempfile::tempdir().unwrap();
        let extra = data.path().join(ACCOUNTS_DIR).join("1");
        std::fs::create_dir_all(&extra).unwrap();
        let log = CommandLog::default();
        let got = list(&f.program, &log, Some(data.path()));
        // The fake answers the same in both folders: the user's own wins for each login.
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|a| a.config_dir.is_none()));
        assert_eq!(log.len(), 2);
        let dirs = f.config_dirs();
        assert_eq!(dirs.len(), 2);
        assert_eq!(dirs[0], "c");
        assert_eq!(dirs[1], format!("c{}", extra.display()));
    }
}
