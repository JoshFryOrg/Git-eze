//! Finds an AI program: the path in settings, else the first match on `PATH` (`claude.exe`,
//! `claude.cmd`, `claude` on Windows; `claude` elsewhere; `codex` the same).

use std::path::{Path, PathBuf};

/// The names `stem` can have on this OS, in the order they are tried.
fn names(stem: &str) -> Vec<String> {
    let ends: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ""]
    } else {
        &[""]
    };
    ends.iter().map(|e| format!("{stem}{e}")).collect()
}

/// `setting` if it is a file, else the first of [`names`] in a folder of `path` (the `PATH`
/// value). `None` when it is not installed.
pub fn find(stem: &str, setting: Option<&Path>, path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    if let Some(p) = setting {
        return p.is_file().then(|| p.to_path_buf());
    }
    let (path, names) = (path?, names(stem));
    for dir in std::env::split_paths(path) {
        for name in &names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// [`find`] with this process's `PATH`.
pub fn claude(setting: Option<&Path>) -> Option<PathBuf> {
    find("claude", setting, std::env::var_os("PATH").as_deref())
}

/// As [`claude`], for `codex`.
pub fn codex(setting: Option<&Path>) -> Option<PathBuf> {
    find("codex", setting, std::env::var_os("PATH").as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_first_then_path() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let name = &names("claude")[0];
        std::fs::write(b.path().join(name), "").unwrap();
        let path = std::env::join_paths([a.path(), b.path()]).unwrap();
        assert_eq!(find("claude", None, Some(&path)), Some(b.path().join(name)));
        // A setting that is not a file finds nothing, rather than silently using PATH.
        assert_eq!(
            find("claude", Some(&a.path().join("nope")), Some(&path)),
            None
        );
        let own = a.path().join("my-claude");
        std::fs::write(&own, "").unwrap();
        assert_eq!(find("claude", Some(&own), Some(&path)), Some(own));
        assert_eq!(find("claude", None, Some(a.path().as_os_str())), None);
    }
}
