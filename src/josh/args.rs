//! Argument vectors for the `josh` program, and the josh filter text for a set of folders. Pure.
//!
//! Every call starts with `--no-distributed-cache`: josh's distributed cache reads and writes refs
//! on the remote, and the app's views must never reach any network or remote of their own.

use std::ffi::OsString;
use std::path::Path;

/// Keeps josh off its distributed cache (no reads or writes of cache refs anywhere).
pub const NO_CACHE: &str = "--no-distributed-cache";

pub fn version() -> Vec<OsString> {
    vec!["--version".into()]
}

/// A filtered clone of `source` (the app's staging copy) at `branch` into `out`. `--no-forge`
/// keeps josh from guessing a forge and talking to it.
pub fn clone(source: &Path, filter: &str, branch: &str, out: &Path) -> Vec<OsString> {
    vec![
        NO_CACHE.into(),
        "clone".into(),
        "--no-forge".into(),
        "-b".into(),
        branch.into(),
        source.into(),
        filter.into(),
        out.into(),
    ]
}

/// Fetches `branch` from the view's origin (the staging copy) and filters it again.
pub fn fetch(branch: &str) -> Vec<OsString> {
    vec![
        NO_CACHE.into(),
        "fetch".into(),
        "-r".into(),
        "origin".into(),
        "-R".into(),
        branch.into(),
    ]
}

/// Writes the view's `branch` back into the staging copy, unfiltered onto its branch.
pub fn push(branch: &str) -> Vec<OsString> {
    vec![
        NO_CACHE.into(),
        "push".into(),
        "origin".into(),
        branch.into(),
    ]
}

/// Why a folder list cannot become a view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterError {
    /// No folder given.
    Empty,
    /// The repository's root, `..`, or a path that leaves it.
    Outside(String),
    /// A name josh cannot take in a combined view (only letters, digits, `.`, `_`, `-`, `/`;
    /// measured with josh r26.12.04, which refuses a quoted name inside `:[...]`).
    Unsupported(String),
}

/// A folder path as git writes it: forward slashes, no leading `./` or slashes, no trailing
/// slash. Refuses `.`/`..` segments, quotes and control characters.
pub fn normalize_folder(folder: &str) -> Result<String, FilterError> {
    let f = folder.trim().replace('\\', "/");
    let parts: Vec<&str> = f
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    let bad =
        |p: &&str| *p == "." || *p == ".." || p.contains('"') || p.chars().any(char::is_control);
    if parts.is_empty() || parts.iter().any(bad) {
        return Err(FilterError::Outside(folder.to_string()));
    }
    Ok(parts.join("/"))
}

fn plain(f: &str) -> bool {
    f.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
}

/// The josh filter for `folders`: one folder becomes `:/<folder>` (its files at the root,
/// quoted when the name needs it); several become `:[::a/,::b/]`, each kept at its own path.
pub fn filter(folders: &[String]) -> Result<String, FilterError> {
    let mut list: Vec<String> = Vec::new();
    for f in folders {
        let n = normalize_folder(f)?;
        if !list.contains(&n) {
            list.push(n);
        }
    }
    match list.as_slice() {
        [] => Err(FilterError::Empty),
        [one] if plain(one) => Ok(format!(":/{one}")),
        [one] => Ok(format!(":/\"{one}\"")),
        many => {
            if let Some(bad) = many.iter().find(|f| !plain(f)) {
                return Err(FilterError::Unsupported(bad.clone()));
            }
            let inner: Vec<String> = many.iter().map(|f| format!("::{f}/")).collect();
            Ok(format!(":[{}]", inner.join(",")))
        }
    }
}

/// Reads `josh r26.12.04` into `26.12.04`.
pub fn parse_version(out: &str) -> Option<String> {
    let v = out.trim().strip_prefix("josh ")?.trim();
    let v = v.strip_prefix('r').unwrap_or(v);
    (!v.is_empty() && v.chars().next()?.is_ascii_digit()).then(|| v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: Vec<OsString>) -> Vec<String> {
        v.into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn argument_vectors() {
        assert_eq!(s(version()), ["--version"]);
        assert_eq!(
            s(clone(
                Path::new("/d/staging.git"),
                ":/front end",
                "main",
                Path::new("/d/work")
            )),
            [
                NO_CACHE,
                "clone",
                "--no-forge",
                "-b",
                "main",
                "/d/staging.git",
                ":/front end",
                "/d/work"
            ]
        );
        assert_eq!(
            s(fetch("feat/x")),
            [NO_CACHE, "fetch", "-r", "origin", "-R", "feat/x"]
        );
        assert_eq!(s(push("main")), [NO_CACHE, "push", "origin", "main"]);
    }

    #[test]
    fn filters() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(filter(&v(&["frontend"])).unwrap(), ":/frontend");
        assert_eq!(filter(&v(&["./src\\ui/"])).unwrap(), ":/src/ui");
        assert_eq!(filter(&v(&["my dir"])).unwrap(), ":/\"my dir\"");
        assert_eq!(
            filter(&v(&["frontend", "backend/api", "frontend/"])).unwrap(),
            ":[::frontend/,::backend/api/]"
        );
        assert_eq!(filter(&[]), Err(FilterError::Empty));
        assert_eq!(
            filter(&v(&["a", "my dir"])),
            Err(FilterError::Unsupported("my dir".into()))
        );
        for bad in ["", "/", "..", "a/../b", ".", "a\"b"] {
            assert!(
                matches!(filter(&v(&[bad])), Err(FilterError::Outside(_))),
                "{bad}"
            );
        }
    }

    #[test]
    fn versions() {
        assert_eq!(
            parse_version("josh r26.12.04\n").as_deref(),
            Some("26.12.04")
        );
        assert_eq!(parse_version("josh 1.2.3").as_deref(), Some("1.2.3"));
        assert_eq!(parse_version("git version 2.5"), None);
        assert_eq!(parse_version("josh "), None);
    }
}
