//! Parser for `git for-each-ref`: branches, remote branches and tags, keyed by the commit they point at.

use std::collections::HashMap;

use super::GitError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefKind {
    Branch,
    Remote,
    Tag,
    /// A stash (`name` is its selector, `stash@{0}`); never read by [`parse`], added from the
    /// stash list.
    Stash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    pub kind: RefKind,
    /// Short name: `main`, `origin/main`, `v1.0`.
    pub name: String,
    /// The commit it resolves to (a tag is peeled to its commit).
    pub target: String,
    /// This branch is checked out.
    pub is_head: bool,
    pub upstream: Option<String>,
    /// Commits on this branch not on its upstream, and the reverse (`0` without an upstream).
    pub ahead: u32,
    pub behind: u32,
    /// The upstream is configured but its remote branch no longer exists.
    pub gone: bool,
}

pub const ARGS: &[&str] = &[
    "for-each-ref",
    "--format=%(refname)%00%(objectname)%00%(*objectname)%00%(HEAD)%00%(upstream:short)%00%(upstream:track,nobracket)",
    "refs/heads",
    "refs/remotes",
    "refs/tags",
];

/// A stash as a ref, so the graph labels the commit it sits on.
pub fn stash_ref(s: &super::stash::Stash) -> Ref {
    Ref {
        kind: RefKind::Stash,
        name: s.selector.clone(),
        target: s.id.clone(),
        is_head: false,
        upstream: None,
        ahead: 0,
        behind: 0,
        gone: false,
    }
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Ref>, GitError> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let f: Vec<&str> = line.split('\0').collect();
        if f.len() != 6 {
            return Err(GitError::Parse {
                what: "refs",
                detail: line.chars().take(200).collect(),
            });
        }
        let full = f[0];
        let (kind, name) = if let Some(n) = full.strip_prefix("refs/heads/") {
            (RefKind::Branch, n)
        } else if let Some(n) = full.strip_prefix("refs/remotes/") {
            if n.ends_with("/HEAD") {
                continue; // origin/HEAD is an alias, not a branch.
            }
            (RefKind::Remote, n)
        } else if let Some(n) = full.strip_prefix("refs/tags/") {
            (RefKind::Tag, n)
        } else {
            continue;
        };
        let target = if f[2].is_empty() { f[1] } else { f[2] };
        let (ahead, behind, gone) = parse_track(f[5]);
        out.push(Ref {
            kind,
            name: name.to_string(),
            target: target.to_string(),
            is_head: f[3] == "*",
            upstream: (!f[4].is_empty()).then(|| f[4].to_string()),
            ahead,
            behind,
            gone,
        });
    }
    Ok(out)
}

/// Reads `%(upstream:track,nobracket)`: `ahead 2`, `behind 1`, `ahead 2, behind 1`, `gone`, or
/// empty (in sync, or no upstream). Untranslated because the runner sets `LC_ALL=C`.
pub fn parse_track(s: &str) -> (u32, u32, bool) {
    let (mut ahead, mut behind) = (0, 0);
    for part in s.split(',').map(str::trim) {
        if part == "gone" {
            return (0, 0, true);
        }
        if let Some(n) = part.strip_prefix("ahead ") {
            ahead = n.parse().unwrap_or(0);
        } else if let Some(n) = part.strip_prefix("behind ") {
            behind = n.parse().unwrap_or(0);
        }
    }
    (ahead, behind, false)
}

/// Splits a remote branch name (`origin/feature/x`) into its remote and branch, matching the
/// longest known remote name (remote names may contain `/`).
pub fn split_remote<'a>(name: &'a str, remotes: &[String]) -> Option<(&'a str, &'a str)> {
    remotes
        .iter()
        .filter(|r| {
            name.len() > r.len() + 1
                && name.starts_with(r.as_str())
                && name.as_bytes()[r.len()] == b'/'
        })
        .max_by_key(|r| r.len())
        .map(|r| (&name[..r.len()], &name[r.len() + 1..]))
}

/// What the server calls the branch `head`: its upstream's name there, else its own.
pub fn on_server(head: &str, upstream: Option<&str>, remotes: &[String]) -> String {
    let up = upstream.and_then(|u| split_remote(u, remotes));
    up.map_or(head, |(_, b)| b).to_string()
}

/// Reads `git ls-remote --tags <remote>` (`<id>\trefs/tags/<name>`, plus `^{}` peeled lines) into
/// the set of tag names the remote has.
pub fn parse_ls_remote_tags(bytes: &[u8]) -> std::collections::HashSet<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(_, r)| r.strip_prefix("refs/tags/"))
        .map(|n| n.strip_suffix("^{}").unwrap_or(n).to_string())
        .collect()
}

/// Groups refs by the commit they point at, for labelling graph rows.
pub fn by_target(refs: &[Ref]) -> HashMap<String, Vec<Ref>> {
    let mut map: HashMap<String, Vec<Ref>> = HashMap::new();
    for r in refs {
        map.entry(r.target.clone()).or_default().push(r.clone());
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_branches_remotes_and_peeled_tags() {
        let a = "a".repeat(40);
        let t = "t".repeat(40);
        let input = format!(
            "refs/heads/main\0{a}\0\0*\0origin/main\0ahead 2, behind 1\n\
             refs/remotes/origin/HEAD\0{a}\0\0 \0\0\n\
             refs/remotes/origin/main\0{a}\0\0 \0\0\n\
             refs/tags/v1\0{t}\0{a}\0 \0\0\n"
        );
        let r = parse(input.as_bytes()).unwrap();
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].kind, RefKind::Branch);
        assert!(r[0].is_head);
        assert_eq!(r[0].upstream.as_deref(), Some("origin/main"));
        assert_eq!(r[1].name, "origin/main");
        assert_eq!(r[2].target, a, "annotated tag peeled to its commit");
        assert_eq!(by_target(&r)[&a].len(), 3);
        assert_eq!((r[0].ahead, r[0].behind, r[0].gone), (2, 1, false));
    }

    #[test]
    fn reads_ls_remote_tags() {
        let a = "a".repeat(40);
        let input = format!(
            "{a}\trefs/tags/v1\n{a}\trefs/tags/v2\n{a}\trefs/tags/v2^{{}}\n{a}\trefs/heads/x\n"
        );
        let tags = parse_ls_remote_tags(input.as_bytes());
        assert_eq!(tags.len(), 2);
        assert!(tags.contains("v1") && tags.contains("v2"));
        assert!(parse_ls_remote_tags(b"").is_empty());
    }

    #[test]
    fn reads_tracking_and_remote_names() {
        assert_eq!(parse_track(""), (0, 0, false));
        assert_eq!(parse_track("ahead 3"), (3, 0, false));
        assert_eq!(parse_track("behind 12"), (0, 12, false));
        assert_eq!(parse_track("gone"), (0, 0, true));
        let remotes = vec!["origin".to_string(), "up/stream".to_string()];
        assert_eq!(
            split_remote("origin/feat/x", &remotes),
            Some(("origin", "feat/x"))
        );
        assert_eq!(
            split_remote("up/stream/main", &remotes),
            Some(("up/stream", "main"))
        );
        assert_eq!(split_remote("other/main", &remotes), None);
        assert_eq!(split_remote("origin", &remotes), None);
    }
}
