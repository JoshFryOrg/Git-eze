//! What the command palette finds besides commands: branches by fuzzy name, and commits by
//! message, author or the start of their id.

use super::palette;
use crate::git::log::Commit;
use crate::git::refs::{Ref, RefKind};

/// The shortest id the palette asks git about, when no loaded commit starts with it.
const ID_MIN: usize = 4;

/// The branches other than the one you are on whose names match `query`, best first (local ones
/// first with nothing typed, those in `recent` before them in its order, so Enter goes back to the
/// branch you came from), as positions in `refs`.
pub fn branches(query: &str, refs: &[Ref], recent: &[String], limit: usize) -> Vec<usize> {
    let of = |kind: RefKind| {
        refs.iter()
            .enumerate()
            .filter(move |(_, r)| r.kind == kind && !r.is_head)
            .map(|(i, _)| i)
    };
    let mut local: Vec<usize> = of(RefKind::Branch).collect();
    // Stable: those never left stay in the order git listed them.
    local.sort_by_key(|&i| {
        recent
            .iter()
            .position(|b| *b == refs[i].name)
            .unwrap_or(usize::MAX)
    });
    let all: Vec<usize> = local.into_iter().chain(of(RefKind::Remote)).collect();
    let mut hits = palette::rank(query, all.iter().map(|&i| refs[i].name.as_str()));
    hits.truncate(limit);
    hits.into_iter().map(|h| all[h]).collect()
}

/// The loaded commits matching `query`, in the graph's order: every typed word is in the message
/// or the author's name or email, or the whole query is the start of the id. A word is matched
/// as typed, not letter by letter: scattered letters match nearly every message.
pub fn commits<'a>(query: &str, commits: &'a [Commit], limit: usize) -> Vec<&'a Commit> {
    let query = query.trim().to_lowercase();
    if query.chars().count() < 2 {
        return Vec::new();
    }
    let words: Vec<&str> = query.split_whitespace().collect();
    commits
        .iter()
        .filter(|c| {
            c.id.starts_with(&query) || {
                let text =
                    format!("{}\n{}\n{}", c.subject, c.author_name, c.author_email).to_lowercase();
                words.iter().all(|w| text.contains(w))
            }
        })
        .take(limit)
        .collect()
}

/// The start of a commit id `query` could be, lowercased: what git is asked about when no loaded
/// commit starts with it.
pub fn id_prefix(query: &str) -> Option<String> {
    let q = query.trim();
    (q.len() >= ID_MIN && q.bytes().all(|b| b.is_ascii_hexdigit())).then(|| q.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn branch(kind: RefKind, name: &str, is_head: bool) -> Ref {
        Ref {
            kind,
            name: name.into(),
            target: "a".into(),
            is_head,
            upstream: None,
            ahead: 0,
            behind: 0,
            gone: false,
        }
    }

    fn commit(id: &str, subject: &str, author: &str) -> Commit {
        Commit {
            id: id.into(),
            parents: Vec::new(),
            author_name: author.into(),
            author_email: format!("{}@example.com", author.to_lowercase()),
            author_time: 0,
            subject: subject.into(),
        }
    }

    #[test]
    fn branches_leave_out_tags_and_the_one_you_are_on() {
        let refs = [
            branch(RefKind::Remote, "origin/topic", false),
            branch(RefKind::Branch, "main", true),
            branch(RefKind::Tag, "topic-1", false),
            branch(RefKind::Branch, "topic", false),
        ];
        assert_eq!(branches("", &refs, &[], 9), [3, 0], "local first");
        assert_eq!(branches("topic", &refs, &[], 9), [3, 0]);
        assert_eq!(branches("orig", &refs, &[], 9), [0]);
        assert_eq!(branches("", &refs, &[], 1), [3]);
        assert!(branches("main", &refs, &[], 9).is_empty());
    }

    #[test]
    fn the_branch_you_came_from_is_first() {
        let refs = [
            branch(RefKind::Branch, "a", false),
            branch(RefKind::Branch, "b", false),
            branch(RefKind::Branch, "main", true),
            branch(RefKind::Branch, "z", false),
        ];
        let recent = ["main", "z", "gone", "b"].map(String::from);
        assert_eq!(branches("", &refs, &recent, 9), [3, 1, 0]);
    }

    #[test]
    fn commits_match_by_words_author_or_id() {
        let all = [
            commit("abcd12", "Fix the login page", "Alice"),
            commit("beef34", "Add a login test", "Bob"),
        ];
        let ids =
            |q: &str| -> Vec<&str> { commits(q, &all, 9).iter().map(|c| c.id.as_str()).collect() };
        assert_eq!(ids("login"), ["abcd12", "beef34"]);
        assert_eq!(ids("LOGIN fix"), ["abcd12"], "any order, any case");
        assert_eq!(ids("login bob"), ["beef34"]);
        assert_eq!(ids("BEEF"), ["beef34"]);
        assert!(ids("ftl").is_empty(), "scattered letters are no match");
        assert!(ids("a").is_empty(), "one letter would match everything");
        assert_eq!(commits("login", &all, 1).len(), 1);
    }

    #[test]
    fn only_something_like_an_id_is_asked_of_git() {
        assert_eq!(id_prefix(" ABCD1 ").as_deref(), Some("abcd1"));
        assert_eq!(id_prefix("abc"), None);
        assert_eq!(id_prefix("main"), None);
        assert_eq!(id_prefix("--all"), None);
    }
}
