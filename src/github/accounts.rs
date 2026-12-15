//! GitHub accounts per repository (phase 13d, D15). The user's own gh config folder holds their
//! usual sign-in; each extra account lives in a gh config folder of its own under the app's data
//! folder (`gh-accounts/<n>`), handed to gh as `GH_CONFIG_DIR`. gh keeps the token in the system
//! credential store as always: the app only ever reads logins (`gh auth status --json hosts`,
//! never `--show-token`), and signs in only by starting `gh auth login` for the user to finish in
//! gh's own browser flow. The account the user's terminals use changes only when they turn on
//! "Terminals follow the app's GitHub account" (phase 13e, [`follow_terminals`]).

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

/// The ways to show `gh auth login` to the user in a terminal window of its own, so they can
/// follow gh's one-time code and browser steps, tried in order until one starts: a program and
/// its arguments (no shell string from the app's side). Windows and Linux terminals inherit
/// `GH_CONFIG_DIR` from the environment the caller sets; macOS Terminal starts a fresh login
/// shell, so there the variable is part of the line it runs ([`login_command_text`], quoted).
/// Empty where the app knows no terminal; the command is then shown to copy.
pub fn terminal_launches(os: &str, gh: &Path, config_dir: &Path) -> Vec<(PathBuf, Vec<String>)> {
    let ghs = gh.to_string_lossy().into_owned();
    let with = |pre: &[&str]| {
        let mut a: Vec<String> = pre.iter().map(|s| s.to_string()).collect();
        a.push(ghs.clone());
        a.extend(login_args());
        a
    };
    match os {
        // `start` opens a new console window that inherits our environment.
        "windows" => vec![(
            "cmd".into(),
            with(&["/c", "start", "RustyGit: gh auth login"]),
        )],
        // Debian's chooser first, then the common desktops' own terminals, then xterm.
        // gnome-terminal takes the command after `--`; the others after `-e`.
        "linux" | "freebsd" | "openbsd" | "netbsd" => vec![
            ("x-terminal-emulator".into(), with(&["-e"])),
            ("gnome-terminal".into(), with(&["--"])),
            ("konsole".into(), with(&["-e"])),
            ("xfce4-terminal".into(), with(&["-x"])),
            ("xterm".into(), with(&["-e"])),
        ],
        // The line goes to AppleScript as an argument (`item 1 of argv`), never spliced into
        // the script itself.
        "macos" => vec![(
            "osascript".into(),
            vec![
                "-e".into(),
                "on run argv".into(),
                "-e".into(),
                "tell application \"Terminal\" to activate".into(),
                "-e".into(),
                "tell application \"Terminal\" to do script (item 1 of argv)".into(),
                "-e".into(),
                "end run".into(),
                login_command_text(os, gh, config_dir),
            ],
        )],
        _ => Vec::new(),
    }
}

/// `s` as one word for a POSIX shell: single-quoted, a `'` inside closed, escaped and reopened.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The command for the user to run themselves, shown beside the button.
pub fn login_command_text(os: &str, gh: &Path, config_dir: &Path) -> String {
    if os == "windows" {
        let cmd = format!("{} {}", gh.display(), login_args().join(" "));
        format!("set GH_CONFIG_DIR={}&& {cmd}", config_dir.display())
    } else {
        format!(
            "GH_CONFIG_DIR={} {} {}",
            sh_quote(&config_dir.to_string_lossy()),
            sh_quote(&gh.to_string_lossy()),
            login_args().join(" ")
        )
    }
}

/// Opens a terminal running `gh auth login` against `config_dir` (created first), trying each of
/// [`terminal_launches`] until one is installed. Logged through a [`Runner`] like every other
/// command; returns once the terminal has been started. With none, the error is the command to
/// run by hand.
pub fn start_login(gh: &Path, config_dir: &Path, log: &CommandLog) -> Result<(), GitError> {
    std::fs::create_dir_all(config_dir).map_err(|e| GitError::Other(e.to_string()))?;
    let os = std::env::consts::OS;
    for (program, args) in terminal_launches(os, gh, config_dir) {
        let mut r = Runner::new(program, std::env::temp_dir(), log.clone());
        r.env
            .push((CONFIG_DIR_ENV.into(), config_dir.as_os_str().to_owned()));
        match r.run(args, Mode::User) {
            Err(GitError::Spawn { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound => {}
            other => return other.map(|_| ()),
        }
    }
    Err(GitError::Other(login_command_text(os, gh, config_dir)))
}

/// Opens a terminal window running `argv` (a program and its arguments), for a sign-in the user
/// finishes there; `config_dir` is handed to gh as `GH_CONFIG_DIR`. Tries each terminal the OS
/// may have, as [`terminal_launches`] does. With none, the error is the command to run by hand.
pub fn start_in_terminal(
    argv: &[String],
    config_dir: Option<&Path>,
    log: &CommandLog,
) -> Result<(), GitError> {
    let os = std::env::consts::OS;
    let line = argv
        .iter()
        .map(|a| {
            if os == "windows" {
                a.clone()
            } else {
                sh_quote(a)
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let with = |pre: &[&str]| {
        let mut a: Vec<String> = pre.iter().map(|s| s.to_string()).collect();
        a.extend(argv.iter().cloned());
        a
    };
    let launches: Vec<(PathBuf, Vec<String>)> = match os {
        "windows" => vec![("cmd".into(), with(&["/c", "start", "RustyGit: sign in"]))],
        "macos" => vec![(
            "osascript".into(),
            vec![
                "-e".into(),
                "on run argv".into(),
                "-e".into(),
                "tell application \"Terminal\" to activate".into(),
                "-e".into(),
                "tell application \"Terminal\" to do script (item 1 of argv)".into(),
                "-e".into(),
                "end run".into(),
                line.clone(),
            ],
        )],
        _ => vec![
            ("x-terminal-emulator".into(), with(&["-e"])),
            ("gnome-terminal".into(), with(&["--"])),
            ("konsole".into(), with(&["-e"])),
            ("xfce4-terminal".into(), with(&["-x"])),
            ("xterm".into(), with(&["-e"])),
        ],
    };
    for (program, args) in launches {
        let mut r = Runner::new(program, std::env::temp_dir(), log.clone());
        if let Some(c) = config_dir {
            r.env
                .push((CONFIG_DIR_ENV.into(), c.as_os_str().to_owned()));
        }
        match r.run(args, Mode::User) {
            Err(GitError::Spawn { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound => {}
            other => return other.map(|_| ()),
        }
    }
    Err(GitError::Other(line))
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

// ---- The account switcher in the top bar (phase 13e) -----------------------------------------

/// One row of the account switcher's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitcherEntry {
    /// A signed-in account; `current` marks the one this tab's repository uses.
    Account { account: Account, current: bool },
    /// "Add another GitHub account".
    Add,
}

/// Whether a saved choice names this account (same login, same config folder).
fn is_choice(a: &Account, chosen: &crate::app::settings::GhAccount) -> bool {
    a.login.eq_ignore_ascii_case(&chosen.login) && a.config_dir == chosen.config_dir
}

/// The account a tab shows for its repository: the saved choice when it is still signed in,
/// otherwise gh's own active account (the first one in the user's own config).
pub fn shown_account(
    accounts: &[Account],
    chosen: Option<&crate::app::settings::GhAccount>,
) -> Option<Account> {
    chosen
        .and_then(|c| accounts.iter().find(|a| is_choice(a, c)))
        .or_else(|| accounts.iter().find(|a| a.config_dir.is_none()))
        .or_else(|| accounts.first())
        .cloned()
}

/// The switcher's list: every account (the shown one marked), then "Add another GitHub account".
pub fn switcher_entries(
    accounts: &[Account],
    chosen: Option<&crate::app::settings::GhAccount>,
) -> Vec<SwitcherEntry> {
    let shown = shown_account(accounts, chosen);
    accounts
        .iter()
        .map(|a| SwitcherEntry::Account {
            current: shown.as_ref() == Some(a),
            account: a.clone(),
        })
        .chain(std::iter::once(SwitcherEntry::Add))
        .collect()
}

/// The top bar shows the switcher only when there is more than one account to choose from.
pub fn show_switcher(accounts: &[Account]) -> bool {
    accounts.len() > 1
}

/// What "Terminals follow the app's GitHub account" does for one account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Follow {
    /// The setting is off: nothing runs.
    Off,
    /// The terminals' account is already this one.
    AlreadyActive,
    /// `gh auth switch` to this login in the user's own gh config.
    Switch,
    /// The login is not signed in to the user's own gh config, so terminals cannot switch to it.
    NotSignedIn,
}

/// Decides [`Follow`] from the setting, the login wanted and the logins of the user's own gh
/// config (active first, as [`parse_logins`] returns them).
pub fn follow_plan(enabled: bool, login: &str, default_logins: &[String]) -> Follow {
    if !enabled {
        return Follow::Off;
    }
    match default_logins
        .iter()
        .position(|l| l.eq_ignore_ascii_case(login))
    {
        Some(0) => Follow::AlreadyActive,
        Some(_) => Follow::Switch,
        None => Follow::NotSignedIn,
    }
}

/// `gh auth switch --hostname <host> --user <login>`.
pub fn auth_switch_args(host: &str, login: &str) -> Vec<String> {
    ["auth", "switch", "--hostname", host, "--user", login]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Makes the user's terminals use `login` when the setting is on: reads the user's own gh config
/// and runs `gh auth switch` there only if that login is signed in to it and not already active.
/// Never touches an app folder and never reads a token. Logged through [`Runner`].
pub fn follow_terminals(
    program: &Path,
    log: &CommandLog,
    enabled: bool,
    login: &str,
) -> Result<Follow, GitError> {
    if !enabled {
        return Ok(Follow::Off);
    }
    let r = runner_in(program, &std::env::temp_dir(), log.clone(), None);
    let logins = parse_logins(&r.run(args::auth_status(), Mode::Background)?)?;
    let plan = follow_plan(true, login, &logins);
    if plan == Follow::Switch {
        r.run(auth_switch_args("github.com", login), Mode::User)?;
    }
    Ok(plan)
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
        let d = Path::new("/d/1");
        let win = terminal_launches("windows", Path::new("gh"), d);
        let (p, args) = &win[0];
        assert_eq!(p, &PathBuf::from("cmd"));
        assert_eq!(
            &args[..4],
            &["/c", "start", "RustyGit: gh auth login", "gh"]
        );
        assert_eq!(&args[4..], &a[..]);
        let t = login_command_text("macos", Path::new("gh"), d);
        assert_eq!(
            t,
            "GH_CONFIG_DIR='/d/1' 'gh' auth login --hostname github.com --web --git-protocol https --skip-ssh-key"
        );
        assert!(terminal_launches("plan9", Path::new("gh"), d).is_empty());
    }

    #[test]
    fn linux_tries_each_terminal_with_its_own_flag() {
        let l = terminal_launches("linux", Path::new("/usr/bin/gh"), Path::new("/d"));
        let names: Vec<_> = l
            .iter()
            .map(|(p, a)| (p.to_string_lossy().into_owned(), a[0].clone()))
            .collect();
        assert_eq!(
            names,
            [
                ("x-terminal-emulator".to_string(), "-e".to_string()),
                ("gnome-terminal".into(), "--".into()),
                ("konsole".into(), "-e".into()),
                ("xfce4-terminal".into(), "-x".into()),
                ("xterm".into(), "-e".into()),
            ]
        );
        assert!(
            l.iter()
                .all(|(_, a)| a[1] == "/usr/bin/gh" && a[2] == "auth")
        );
    }

    #[test]
    fn mac_passes_the_quoted_line_to_terminal_as_an_argument() {
        let d = Path::new("/Users/o'neil/Library/RustyGit/gh/1");
        let m = terminal_launches("macos", Path::new("/opt/homebrew/bin/gh"), d);
        let (p, args) = &m[0];
        assert_eq!(p, &PathBuf::from("osascript"));
        assert!(
            args.iter()
                .take(args.len() - 1)
                .all(|a| !a.contains("o'neil"))
        );
        assert_eq!(
            args.last().unwrap(),
            "GH_CONFIG_DIR='/Users/o'\\''neil/Library/RustyGit/gh/1' '/opt/homebrew/bin/gh' auth login --hostname github.com --web --git-protocol https --skip-ssh-key"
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

    fn acct(login: &str, dir: Option<&str>) -> Account {
        Account {
            login: login.into(),
            config_dir: dir.map(PathBuf::from),
        }
    }

    #[test]
    fn a_tab_shows_its_choice_or_the_default() {
        use crate::app::settings::GhAccount;
        let list = vec![acct("me", None), acct("work", Some("1"))];
        assert_eq!(shown_account(&list, None), Some(acct("me", None)));
        let work = GhAccount {
            login: "work".into(),
            config_dir: Some("1".into()),
        };
        assert_eq!(
            shown_account(&list, Some(&work)),
            Some(acct("work", Some("1")))
        );
        let gone = GhAccount {
            login: "old".into(),
            config_dir: Some("9".into()),
        };
        assert_eq!(shown_account(&list, Some(&gone)), Some(acct("me", None)));
        assert_eq!(shown_account(&[], None), None);
        let e = switcher_entries(&list, Some(&work));
        assert_eq!(
            e,
            vec![
                SwitcherEntry::Account {
                    account: acct("me", None),
                    current: false
                },
                SwitcherEntry::Account {
                    account: acct("work", Some("1")),
                    current: true
                },
                SwitcherEntry::Add,
            ]
        );
        assert!(show_switcher(&list));
        assert!(!show_switcher(&list[..1]));
    }

    #[test]
    fn terminal_follow_runs_only_when_on_and_signed_in() {
        let logins = vec!["me".to_string(), "work".to_string()];
        assert_eq!(follow_plan(false, "work", &logins), Follow::Off);
        assert_eq!(follow_plan(true, "me", &logins), Follow::AlreadyActive);
        assert_eq!(follow_plan(true, "Work", &logins), Follow::Switch);
        assert_eq!(follow_plan(true, "other", &logins), Follow::NotSignedIn);
        assert_eq!(
            auth_switch_args("github.com", "work"),
            [
                "auth",
                "switch",
                "--hostname",
                "github.com",
                "--user",
                "work"
            ]
        );
    }

    #[test]
    fn follow_switches_through_gh_only_when_the_setting_is_on() {
        let f = FakeGh::new();
        f.answer("auth-status", TWO);
        f.answer("auth-switch", "");
        let log = CommandLog::default();
        assert_eq!(
            follow_terminals(&f.program, &log, false, "work").unwrap(),
            Follow::Off
        );
        assert!(f.calls().is_empty(), "nothing runs with the setting off");
        assert_eq!(
            follow_terminals(&f.program, &log, true, "work").unwrap(),
            Follow::Switch
        );
        let calls = f.calls();
        assert!(calls[0].starts_with("auth status"));
        assert_eq!(calls[1], "auth switch --hostname github.com --user work");
        assert_eq!(f.config_dirs()[1], "c", "the user's own gh config");
        assert_eq!(
            follow_terminals(&f.program, &log, true, "stranger").unwrap(),
            Follow::NotSignedIn
        );
        assert_eq!(
            f.calls().len(),
            3,
            "no switch for an account not signed in there"
        );
    }
}
