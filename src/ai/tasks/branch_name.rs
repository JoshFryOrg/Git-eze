//! Branch name suggestions (plan feature 7): from the user's sentence and the prefixes the
//! repository's branches already use; every name is checked with `git check-ref-format`.

use serde_json::Value;

use crate::ai::{AiError, ErrorKind, Request, Task};
use crate::git::Mode;
use crate::git::repo::Repo;

pub const SCHEMA: &str = r#"{"type":"object","properties":{"names":{"type":"array","items":{"type":"string"},"maxItems":5}},"required":["names"],"additionalProperties":false}"#;

pub const INSTRUCTIONS: &str = "Suggest up to five short git branch names for the work described \
in <description>. Use lower case words joined by hyphens, and the prefix style of <prefixes> \
(such as feat/ or fix/) when the repository has one.";

/// The prefixes (the part before a `/`) of the local branches, most used first.
pub fn prefixes(branches: &[String]) -> Vec<String> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for b in branches {
        if let Some((p, _)) = b.split_once('/') {
            match counts.iter_mut().find(|(q, _)| q == p) {
                Some((_, n)) => *n += 1,
                None => counts.push((p.to_string(), 1)),
            }
        }
    }
    counts.sort_by_key(|c| std::cmp::Reverse(c.1));
    counts.into_iter().map(|(p, _)| format!("{p}/")).collect()
}

/// The local branch names (`git for-each-ref refs/heads`).
pub async fn local_branches(repo: &Repo) -> Vec<String> {
    repo.git
        .run_async(
            ["for-each-ref", "--format=%(refname:short)", "refs/heads"],
            Mode::Background,
        )
        .await
        .map(|o| {
            String::from_utf8_lossy(&o)
                .lines()
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub fn request(description: &str, prefixes: &[String]) -> Request {
    Request {
        task: Task::BranchName,
        input: super::compose(
            INSTRUCTIONS,
            &[
                ("description", description),
                ("prefixes", &prefixes.join("\n")),
            ],
        ),
        schema: SCHEMA,
    }
}

/// The suggested names, trimmed; validity is checked by [`valid`].
pub fn parse(v: &Value) -> Result<Vec<String>, AiError> {
    if v.get("names").and_then(Value::as_array).is_none() {
        return Err(AiError::new(
            ErrorKind::NoStructuredOutput,
            "Claude's answer has no \"names\".",
        ));
    }
    Ok(super::str_list(v, "names"))
}

/// The names git accepts as a branch (`git check-ref-format --branch`), without duplicates.
pub async fn valid(repo: &Repo, names: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in names {
        if out.contains(&n) {
            continue;
        }
        let ok = repo
            .git
            .run_async(
                ["check-ref-format", "--branch", n.as_str()],
                Mode::Background,
            )
            .await
            .is_ok();
        if ok {
            out.push(n);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{init, user_repo};
    use serde_json::json;

    #[test]
    fn prefixes_most_used_first() {
        let b: Vec<String> = ["feat/a", "fix/b", "feat/c", "main"]
            .map(String::from)
            .to_vec();
        assert_eq!(prefixes(&b), ["feat/", "fix/"]);
    }

    #[test]
    fn invalid_names_are_dropped() {
        let t = tempfile::tempdir().unwrap();
        init(t.path());
        let repo = user_repo(t.path());
        let names =
            parse(&json!({"names": ["feat/search", "bad..name", "has space", "feat/search"]}))
                .unwrap();
        assert_eq!(valid(&repo, names).wait(), ["feat/search"]);
        assert!(parse(&json!({})).is_err());
    }
}
