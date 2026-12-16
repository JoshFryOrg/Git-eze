//! Finds the provider program: the path in settings, else the first match on `PATH`
//! (`claude.exe`, `claude.cmd`, `claude` on Windows; `claude` elsewhere).

use std::path::{Path, PathBuf};

/// The names `claude` can have on this OS, in the order they are tried.
pub fn names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["claude.exe", "claude.cmd", "claude"]
    } else {
        &["claude"]
    }
}

/// `setting` if it is a file, else the first of [`names`] in a folder of `path` (the `PATH`
/// value). `None` when Claude Code is not installed.
pub fn find(setting: Option<&Path>, path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    if let Some(p) = setting {
        return p.is_file().then(|| p.to_path_buf());
    }
    let path = path?;
    for dir in std::env::split_paths(path) {
        for name in names() {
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
    find(setting, std::env::var_os("PATH").as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_first_then_path() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let name = names()[0];
        std::fs::write(b.path().join(name), "").unwrap();
        let path = std::env::join_paths([a.path(), b.path()]).unwrap();
        assert_eq!(find(None, Some(&path)), Some(b.path().join(name)));
        // A setting that is not a file finds nothing, rather than silently using PATH.
        assert_eq!(find(Some(&a.path().join("nope")), Some(&path)), None);
        let own = a.path().join("my-claude");
        std::fs::write(&own, "").unwrap();
        assert_eq!(find(Some(&own), Some(&path)), Some(own));
        assert_eq!(find(None, Some(a.path().as_os_str())), None);
    }
}
