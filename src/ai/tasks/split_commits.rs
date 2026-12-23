//! Commits split by AI: the uncommitted changes, numbered, come back as groups with a message
//! each. The answer only names numbers. Which change is in which commit is settled here: one
//! named twice stays with the first commit that named it, a number that was not sent is
//! dropped, and a change nobody named is left uncommitted. The user edits the groups, and
//! `git::split_commits` makes them.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::commit_message;
use crate::ai::context::{self, FileChange, Limits, Prepared};
use crate::ai::secrets;
use crate::ai::{AiError, ErrorKind, Request, Task};
use crate::git::GitError;
use crate::git::repo::Repo;
use crate::git::split_commits::{Group, Work};

pub const SCHEMA: &str = r#"{"type":"object","properties":{"commits":{"type":"array","items":{"type":"object","properties":{"changes":{"type":"array","items":{"type":"integer"}},"subject":{"type":"string","maxLength":72},"body":{"type":"string"}},"required":["changes","subject","body"],"additionalProperties":false}}},"required":["commits"],"additionalProperties":false}"#;

pub const INSTRUCTIONS: &str = "Split the uncommitted changes in <changes> into a small set of \
commits, each one thing a reviewer can read by itself. Every change has a number; list the \
numbers that belong in each commit, use each number once, and put the commits in the order they \
should be made, so each one makes sense after those before it. Keep changes that need each other \
together (a function and its callers, code and its tests). One commit is a fine answer when it \
is all one thing. Give each commit a subject of at most 72 characters, in the imperative mood, \
with no trailing full stop, and a body that says what changed and why in plain sentences wrapped \
at 72 columns, empty when it is trivial. Follow the style of the subjects in <recent-subjects> \
(capitalisation, prefixes, language).";

/// What one call sends.
#[derive(Clone, Debug, Default)]
pub struct Input {
    pub prepared: Prepared,
    pub subjects: Vec<String>,
    pub conventional: bool,
    /// The changes each number stands for, the first being number 1. A file sent only as its
    /// stat line has one number for all of it.
    pub offered: Vec<Vec<usize>>,
}

fn as_change(f: &crate::git::split_commits::ChangedFile) -> FileChange {
    // A renamed file is held back for either of its names.
    let old = f.old.as_ref().map(|e| e.path.as_str());
    let path = old.filter(|p| secrets::secret_path(p));
    FileChange {
        path: path.unwrap_or(f.path()).to_string(),
        diff: f.patch.clone(),
        binary: f.binary,
        ignored: false,
        added: f.added,
        removed: f.removed,
    }
}

/// `work` through the privacy filter, numbered. What is held back gets no number.
pub async fn gather(
    repo: &Repo,
    work: &Work,
    limits: &Limits,
    conventional: bool,
) -> Result<Input, GitError> {
    let mut files: Vec<FileChange> = work.files.iter().map(as_change).collect();
    let ix_of: HashMap<String, usize> = files
        .iter()
        .enumerate()
        .map(|(ix, f)| (f.path.clone(), ix))
        .collect();
    context::mark_ignored(repo, &mut files).await?;
    let mut prepared = context::filter(files, limits);
    let sent: HashMap<usize, bool> = prepared
        .files
        .iter()
        .filter_map(|f| Some((*ix_of.get(&f.path)?, f.summarised)))
        .collect();
    let mut offered: Vec<Vec<usize>> = Vec::new();
    let mut text = String::new();
    let mut whole = HashSet::new();
    for (id, c) in work.changes.iter().enumerate() {
        let all_sent = c.files.iter().all(|f| sent.contains_key(f));
        let Some(first) = c.files.first().filter(|_| all_sent) else {
            continue;
        };
        let summarised = c.files.iter().any(|f| sent.get(f) == Some(&true));
        if summarised && !whole.insert(*first) {
            continue;
        }
        offered.push(match summarised {
            true => work.of_file(*first),
            false => vec![id],
        });
        let part = match work.piece(id).filter(|_| !summarised) {
            Some((n, of)) => format!(" (part {n} of {of})"),
            None => String::new(),
        };
        text.push_str(&format!(
            "=== change {}: {}{part}\n",
            offered.len(),
            work.path(id)
        ));
        match summarised {
            true => {
                let f = &work.files[*first];
                text.push_str(&format!(
                    "+{} -{} (diff not included)\n",
                    f.added, f.removed
                ));
            }
            false => text.push_str(&work.text(id)),
        }
        if !text.ends_with('\n') {
            text.push('\n');
        }
    }
    prepared.text = text;
    Ok(Input {
        prepared,
        subjects: commit_message::recent_subjects(repo).await,
        conventional,
        offered,
    })
}

pub fn request(input: &Input) -> Request {
    let mut instructions = INSTRUCTIONS.to_string();
    if input.conventional {
        instructions.push_str(
            " Use Conventional Commits: each subject is `type(scope): summary` with type one of \
             feat, fix, docs, style, refactor, perf, test, build, ci, chore or revert; scope \
             optional.",
        );
    }
    Request {
        task: Task::SplitCommits,
        input: super::compose(
            &instructions,
            &[
                ("recent-subjects", &input.subjects.join("\n")),
                ("changes", &input.prepared.text),
            ],
        ),
        schema: SCHEMA,
    }
}

/// Reads the groups: each change in the first commit that named it, and nothing that was not
/// offered. A commit left with no change goes.
pub fn parse(v: &Value, offered: &[Vec<usize>]) -> Result<Vec<Group>, AiError> {
    let none = || {
        AiError::new(
            ErrorKind::NoStructuredOutput,
            "Claude did not suggest any commits.",
        )
    };
    let list = v
        .get("commits")
        .and_then(Value::as_array)
        .ok_or_else(none)?;
    let mut seen = HashSet::new();
    let mut groups = Vec::new();
    for c in list {
        let numbers = c.get("changes").and_then(Value::as_array);
        let mut changes: Vec<usize> = numbers
            .into_iter()
            .flatten()
            .filter_map(|n| usize::try_from(n.as_u64()?).ok()?.checked_sub(1))
            .filter_map(|n| offered.get(n))
            .flatten()
            .copied()
            .filter(|id| seen.insert(*id))
            .collect();
        if changes.is_empty() {
            continue;
        }
        changes.sort_unstable();
        groups.push(Group {
            message: commit_message::parse(c)?.text(),
            changes,
        });
    }
    if groups.is_empty() {
        return Err(none());
    }
    Ok(groups)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::context::SkipReason;
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{git, init, user_repo};
    use crate::git::split_commits::check;
    use serde_json::json;

    #[test]
    fn the_answer_never_decides_twice_or_beyond_what_was_sent() {
        // Number 2 stands for two changes; change 4 was held back.
        let offered = [vec![0], vec![1, 2], vec![3]];
        let v = json!({"commits": [
            {"changes": [2, 2, 9, 0, -1], "subject": "First.", "body": "Why"},
            {"changes": [2], "subject": "Nothing left", "body": ""},
            {"changes": [1, 2], "subject": "Second", "body": ""},
        ]});
        let g = parse(&v, &offered).unwrap();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].changes, [1, 2]);
        assert_eq!(g[0].message, "First\n\nWhy");
        assert_eq!(g[1].changes, [0]);
        assert!(check(&g, 5).is_ok());
        for v in [
            json!({}),
            json!({"commits": []}),
            json!({"commits": [{"changes": [7], "subject": "x", "body": ""}]}),
        ] {
            assert!(parse(&v, &offered).is_err());
        }
    }

    #[test]
    fn what_is_held_back_gets_no_number() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("r");
        std::fs::create_dir(&d).unwrap();
        init(&d);
        let write = |f: &str, text: &str| std::fs::write(d.join(f), text).unwrap();
        let lines = |a: &str, z: &str| format!("{a}\n{}{z}\n", "same\n".repeat(12));
        write("a.txt", &lines("one", "end"));
        write("big.txt", &lines("one", "end"));
        git(&d, &["add", "-A"]);
        git(&d, &["commit", "-qm", "Start the log"]);
        write("a.txt", &lines("ONE", "END"));
        write("big.txt", &lines(&"x".repeat(900), "END"));
        write(".env", "TOKEN=abc\n");
        write("picture.bin", "\0\0");
        let repo = user_repo(&d);
        let work = repo.read_work().wait().unwrap();
        let limits = Limits {
            total: 700,
            ..Limits::default()
        };
        let input = gather(&repo, &work, &limits, true).wait().unwrap();
        // Two parts of a.txt, and big.txt as one: only its stat line fits.
        assert_eq!(input.offered.len(), 3);
        assert_eq!(input.offered[2].len(), 2);
        let sent = request(&input).input;
        assert!(sent.contains("=== change 2: a.txt (part 2 of 2)"), "{sent}");
        assert!(sent.contains("change 3: big.txt\n+2 -2 (diff not included)"));
        assert!(sent.contains("Start the log") && sent.contains("Conventional"));
        assert!(!sent.contains("TOKEN") && !sent.contains("xxxx"));
        let held: Vec<_> = input.prepared.skipped.iter().map(|s| &s.reason).collect();
        assert!(held.contains(&&SkipReason::Binary) && input.prepared.has_secret());
    }
}
