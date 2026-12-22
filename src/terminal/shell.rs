//! Which shell the terminal starts: the one chosen in Settings, else the user's own. Always a full
//! path (never looked up in the repository's folder, where a cloned project could plant one).

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// A shell and how it is started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl Launch {
    fn new(program: PathBuf) -> Self {
        let args = args_for(&program);
        Self { program, args }
    }

    /// The shell's own name, `pwsh` or `bash`.
    pub fn name(&self) -> String {
        stem(&self.program)
    }
}

/// A program's name without its folder and `.exe`, in lower case.
pub fn stem(program: &Path) -> String {
    program
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

/// Whether a program of this name is a shell: one waiting at its prompt is not "something running".
pub fn is_shell(name: &str) -> bool {
    matches!(
        name,
        "cmd"
            | "powershell"
            | "pwsh"
            | "bash"
            | "sh"
            | "zsh"
            | "fish"
            | "dash"
            | "ksh"
            | "nu"
            | "tcsh"
            | "csh"
            | "wsl"
            | "login"
    )
}

fn args_for(program: &Path) -> Vec<String> {
    let own = |a: &[&str]| a.iter().map(|s| s.to_string()).collect();
    match stem(program).as_str() {
        "pwsh" | "powershell" => own(&["-NoLogo"]),
        // Git Bash sets up its own PATH only as a login shell.
        "bash" if cfg!(windows) => own(&["--login", "-i"]),
        // macOS terminals start login shells: that is where people's PATH is set there.
        "zsh" | "bash" | "fish" | "sh" if cfg!(target_os = "macos") => own(&["-l"]),
        _ => Vec::new(),
    }
}

/// Where shells are looked for: this process's environment, or a test's.
pub struct Look<'a> {
    pub var: &'a dyn Fn(&str) -> Option<std::ffi::OsString>,
    pub is_file: &'a dyn Fn(&Path) -> bool,
}

/// A program file is there. Windows' own app links (PowerShell from the Microsoft Store) cannot be
/// opened as files, so the link itself counts.
pub fn program_exists(path: &Path) -> bool {
    path.is_file() || (cfg!(windows) && path.symlink_metadata().is_ok_and(|m| !m.is_dir()))
}

/// The shells found on this computer, the one started by default first.
pub fn found(look: &Look) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| {
        if p.is_absolute() && !out.contains(&p) && (look.is_file)(&p) {
            out.push(p);
        }
    };
    if cfg!(windows) {
        for dir in path_dirs((look.var)("PATH").as_deref()) {
            add(dir.join("pwsh.exe"));
        }
        if let Some(root) = (look.var)("SystemRoot") {
            add(Path::new(&root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
        }
        if let Some(cmd) = (look.var)("ComSpec") {
            add(cmd.into());
        }
        for base in ["ProgramFiles", "LOCALAPPDATA"] {
            if let Some(base) = (look.var)(base) {
                add(Path::new(&base).join(r"Git\bin\bash.exe"));
                add(Path::new(&base).join(r"Programs\Git\bin\bash.exe"));
            }
        }
    } else {
        if let Some(own) = (look.var)("SHELL") {
            add(own.into());
        }
        for p in ["/bin/zsh", "/bin/bash", "/usr/bin/fish", "/bin/sh"] {
            add(p.into());
        }
    }
    out
}

/// The folders of `PATH` with a full path; a relative one would depend on the current folder.
fn path_dirs(path: Option<&OsStr>) -> Vec<PathBuf> {
    path.map(|p| {
        std::env::split_paths(p)
            .filter(|d| d.is_absolute())
            .collect()
    })
    .unwrap_or_default()
}

/// The shell to start: `setting` when there is one, else the first [`found`]. `Err` names the
/// chosen program when it is not there (it is never swapped for another in silence).
pub fn choose(setting: Option<&Path>, look: &Look) -> Result<Launch, Option<PathBuf>> {
    match setting {
        Some(p) if p.is_absolute() && (look.is_file)(p) => Ok(Launch::new(p.to_path_buf())),
        Some(p) => Err(Some(p.to_path_buf())),
        None => found(look).into_iter().next().map(Launch::new).ok_or(None),
    }
}

/// [`found`] and [`choose`] look at this process's environment and disk.
pub fn here() -> Look<'static> {
    Look {
        var: &|name| std::env::var_os(name),
        is_file: &program_exists,
    }
}

/// What the shell's environment has beyond the app's own: what kind of terminal this is, and
/// `extra` (the account folder of the repository's provider program: a path, never a token).
pub fn environment(extra: &[(String, String)]) -> HashMap<String, String> {
    let mut env: HashMap<String, String> = [
        ("TERM", "xterm-256color"),
        ("COLORTERM", "truecolor"),
        ("TERM_PROGRAM", "Git-eze"),
        ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION")),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    env.extend(extra.iter().cloned());
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(vars: &[(&str, &str)], files: &[&str], f: impl FnOnce(&Look)) {
        let var = |name: &str| {
            vars.iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.into())
        };
        let is_file = |p: &Path| files.iter().any(|f| Path::new(f) == p);
        f(&Look {
            var: &var,
            is_file: &is_file,
        });
    }

    #[cfg(windows)]
    #[test]
    fn windows_prefers_powershell_7_then_windows_powershell_then_cmd() {
        const PS: &str = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
        const CMD: &str = r"C:\Windows\System32\cmd.exe";
        let vars = [
            // The current folder and a relative one are never looked in.
            ("PATH", r".;tools;C:\ps7"),
            ("SystemRoot", r"C:\Windows"),
            ("ComSpec", CMD),
        ];
        look(&vars, &[r"C:\ps7\pwsh.exe", PS, CMD], |l| {
            let s = choose(None, l).unwrap();
            assert_eq!(s.program, Path::new(r"C:\ps7\pwsh.exe"));
            assert_eq!(s.args, ["-NoLogo"]);
            assert_eq!(found(l).len(), 3);
        });
        look(&vars, &["pwsh.exe", r"tools\pwsh.exe", PS, CMD], |l| {
            assert_eq!(choose(None, l).unwrap().program, Path::new(PS));
        });
        look(&vars, &[CMD], |l| {
            let s = choose(None, l).unwrap();
            assert_eq!((s.name().as_str(), s.args.len()), ("cmd", 0));
        });
        look(&vars, &[], |l| assert_eq!(choose(None, l), Err(None)));
    }

    #[cfg(windows)]
    #[test]
    fn git_bash_is_a_login_shell() {
        let bash = r"C:\Program Files\Git\bin\bash.exe";
        look(&[], &[bash], |l| {
            let s = choose(Some(Path::new(bash)), l).unwrap();
            assert_eq!(s.args, ["--login", "-i"]);
        });
    }

    #[cfg(unix)]
    #[test]
    fn unix_starts_the_users_own_shell() {
        look(&[("SHELL", "/opt/fish")], &["/opt/fish", "/bin/sh"], |l| {
            assert_eq!(choose(None, l).unwrap().program, Path::new("/opt/fish"));
        });
        look(&[], &["/bin/sh"], |l| {
            assert_eq!(choose(None, l).unwrap().program, Path::new("/bin/sh"));
        });
    }

    #[test]
    fn a_chosen_shell_that_is_gone_is_said_not_swapped() {
        let gone = if cfg!(windows) {
            r"C:\gone\sh.exe"
        } else {
            "/gone/sh"
        };
        look(&[], &[], |l| {
            assert_eq!(choose(Some(Path::new(gone)), l), Err(Some(gone.into())));
        });
        // Nor a bare name, which would be looked up in the repository's folder.
        look(&[], &["pwsh.exe"], |l| {
            assert!(choose(Some(Path::new("pwsh.exe")), l).is_err());
        });
    }

    #[test]
    fn the_environment_says_what_terminal_this_is() {
        let env = environment(&[("GH_CONFIG_DIR".into(), "/data/1".into())]);
        assert_eq!(env["TERM"], "xterm-256color");
        assert_eq!(env["GH_CONFIG_DIR"], "/data/1");
    }

    #[test]
    fn this_computer_has_a_shell() {
        let s = choose(None, &here()).unwrap();
        assert!(s.program.is_absolute());
        assert!(is_shell(&s.name()) || cfg!(unix), "{s:?}");
    }
}
