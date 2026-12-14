//! Parser for `git for-each-ref`: branches, remote branches and tags, keyed by the commit they point at.

use std::collections::HashMap;

use super::GitError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefKind {
    Branch,
    Remote,
    Tag,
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
}

pub const ARGS: &[&str] = &[
    "for-each-ref",
    "--format=%(refname)%00%(objectname)%00%(*objectname)%00%(HEAD)%00%(upstream:short)",
    "refs/heads",
    "refs/remotes",
    "refs/tags",
];

pub fn parse(bytes: &[u8]) -> Result<Vec<Ref>, GitError> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let f: Vec<&str> = line.split('\0').collect();
        if f.len() != 5 {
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
        out.push(Ref {
            kind,
            name: name.to_string(),
            target: target.to_string(),
            is_head: f[3] == "*",
            upstream: (!f[4].is_empty()).then(|| f[4].to_string()),
        });
    }
    Ok(out)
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
            "refs/heads/main\0{a}\0\0*\0origin/main\n\
             refs/remotes/origin/HEAD\0{a}\0\0 \0\n\
             refs/remotes/origin/main\0{a}\0\0 \0\n\
             refs/tags/v1\0{t}\0{a}\0 \0\n"
        );
        let r = parse(input.as_bytes()).unwrap();
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].kind, RefKind::Branch);
        assert!(r[0].is_head);
        assert_eq!(r[0].upstream.as_deref(), Some("origin/main"));
        assert_eq!(r[1].name, "origin/main");
        assert_eq!(r[2].target, a, "annotated tag peeled to its commit");
        assert_eq!(by_target(&r)[&a].len(), 3);
    }
}
