//! Version text: reading `--version` output and release tags, and comparing versions. Pure, so
//! each is tested on recorded output.

use std::cmp::Ordering;

/// Reads `git version 2.56.0.windows.2` into `2.56.0.windows.2`.
pub fn parse_git(out: &str) -> Option<String> {
    after_prefix(out, "git version ")
}

/// Reads `gh version 2.103.3 (2026-10-26)` (and the release link on the next line) into
/// `2.103.3`.
pub fn parse_gh(out: &str) -> Option<String> {
    after_prefix(out, "gh version ")
}

/// Reads `2.0.14 (Claude Code)` into `2.0.14`.
pub fn parse_claude(out: &str) -> Option<String> {
    let v = out.lines().next()?.split_whitespace().next()?;
    v.starts_with(|c: char| c.is_ascii_digit())
        .then(|| v.to_string())
}

/// Reads `codex-cli 0.180.0` into `0.180.0`.
pub fn parse_codex(out: &str) -> Option<String> {
    after_prefix(out, "codex-cli ")
}

/// Reads `josh r26.12.04` into `26.12.04`.
pub fn parse_josh(out: &str) -> Option<String> {
    crate::josh::args::parse_version(out)
}

fn after_prefix(out: &str, prefix: &str) -> Option<String> {
    let line = out.lines().next()?.trim();
    let v = line.strip_prefix(prefix)?.split_whitespace().next()?;
    v.starts_with(|c: char| c.is_ascii_digit())
        .then(|| v.to_string())
}

/// A release tag as a version: `v2.107.0` and `r26.12.04` lose their letter, `rust-v0.180.0`
/// (Codex) what is before it too;
/// `v2.56.1.windows.2` becomes `2.56.1.windows.2`.
pub fn from_tag(tag: &str) -> String {
    let t = tag.trim();
    let t = t.strip_prefix("rust-").unwrap_or(t);
    match t.strip_prefix(['v', 'r', 'V']) {
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit()) => rest.to_string(),
        _ => t.to_string(),
    }
}

/// The numbers of a version and whether it is a pre-release (`1.2.0-rc.1`). Words between the
/// numbers are skipped, so git for Windows' `2.56.0.windows.2` is `[2, 56, 0, 2]`.
fn parts(v: &str) -> (Vec<u64>, bool) {
    let v = from_tag(v);
    let (main, pre) = match v.split_once('-') {
        Some((m, _)) => (m.to_string(), true),
        None => (v, false),
    };
    let nums = main
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect();
    (nums, pre)
}

/// Orders two versions: number by number (a missing number is 0), then a release after its own
/// pre-releases.
pub fn compare(a: &str, b: &str) -> Ordering {
    let ((na, pa), (nb, pb)) = (parts(a), parts(b));
    let len = na.len().max(nb.len());
    for i in 0..len {
        let (x, y) = (
            na.get(i).copied().unwrap_or(0),
            nb.get(i).copied().unwrap_or(0),
        );
        match x.cmp(&y) {
            Ordering::Equal => {}
            o => return o,
        }
    }
    // Equal numbers: the pre-release is older.
    pb.cmp(&pa)
}

/// `latest` is newer than `installed`.
pub fn is_newer(installed: &str, latest: &str) -> bool {
    compare(latest, installed) == Ordering::Greater
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_claude_code_version() {
        assert_eq!(
            parse_claude("2.0.14 (Claude Code)\n").as_deref(),
            Some("2.0.14")
        );
        assert_eq!(parse_claude("error: no\n"), None);
    }

    #[test]
    fn reads_version_output() {
        assert_eq!(
            parse_git("git version 2.56.0.windows.2\n").as_deref(),
            Some("2.56.0.windows.2")
        );
        assert_eq!(
            parse_git("git version 2.47.1 (Apple Git-140)").as_deref(),
            Some("2.47.1")
        );
        assert_eq!(
            parse_gh("gh version 2.103.3 (2026-10-26)\nhttps://github.com/cli/cli/releases/tag/v2.103.3\n")
                .as_deref(),
            Some("2.103.3")
        );
        assert_eq!(parse_josh("josh r26.12.04\n").as_deref(), Some("26.12.04"));
        assert_eq!(parse_git("gh version 2.1"), None);
        assert_eq!(parse_gh("gh version dev"), None);
        assert_eq!(parse_git(""), None);
    }

    #[test]
    fn tags_lose_their_letter() {
        assert_eq!(from_tag("v2.107.0"), "2.107.0");
        assert_eq!(from_tag("r26.12.04"), "26.12.04");
        assert_eq!(from_tag("v2.56.1.windows.2"), "2.56.1.windows.2");
        assert_eq!(from_tag("0.2.0"), "0.2.0");
        assert_eq!(from_tag("release"), "release");
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("2.103.3", "v2.107.0"));
        assert!(!is_newer("2.107.0", "v2.107.0"));
        assert!(!is_newer("2.108.0", "v2.107.0"));
        assert!(is_newer("2.9.0", "2.10.0"), "numbers, not text");
        assert!(is_newer("2.56.0.windows.2", "v2.56.1.windows.2"));
        assert!(is_newer("2.56.1.windows.1", "v2.56.1.windows.2"));
        assert!(!is_newer("2.56.1.windows.2", "v2.56.1.windows.2"));
        assert!(is_newer("26.11.20", "r26.12.04"));
        assert!(is_newer("1.0.0-rc.1", "1.0.0"), "a release after its rc");
        assert!(!is_newer("1.0.0", "1.0.0-rc.2"));
        assert_eq!(compare("1.2", "1.2.0"), Ordering::Equal);
        assert!(is_newer("0.1.0", "0.1.1"));
    }
}
