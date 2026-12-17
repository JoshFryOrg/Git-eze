//! Rebase plan suggestions (plan feature 9): the commits of an interactive rebase (subjects and
//! file counts only), with a suggested action each. Only the list's own commits and actions are
//! accepted, and a suggested drop is never pre-selected: it comes back as a pick marked
//! `drop_suggested` for the user to choose.

use serde_json::Value;

use crate::ai::{AiError, ErrorKind, Request, Task};
use crate::git::repo::Repo;
use crate::git::{GitError, Mode};

pub const SCHEMA: &str = r#"{"type":"object","properties":{"steps":{"type":"array","items":{"type":"object","properties":{"id":{"type":"string"},"action":{"type":"string","enum":["pick","squash","fixup","reword","drop"]},"message":{"type":"string"},"reason":{"type":"string"}},"required":["id","action"],"additionalProperties":false}}},"required":["steps"],"additionalProperties":false}"#;

pub const INSTRUCTIONS: &str = "Suggest how to tidy the commits in <commits> (oldest first, one \
per line: id, subject, then how many files changed) before they are shared: fold fixes into the \
commit they fix (fixup or squash, placed right after it), reword unclear subjects (give the new \
subject in message), and keep the rest as pick. Use drop only for a commit that clearly does \
nothing useful, and say why in reason. Return every commit once, in the order they should be \
applied.";

/// One commit of the rebase list as sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub subject: String,
    pub files: usize,
}

/// The commits after `base` up to HEAD, oldest first, first parent only.
pub async fn gather(repo: &Repo, base: &str) -> Result<Vec<Commit>, GitError> {
    let out = repo
        .git
        .run_async(
            [
                "log",
                "--no-color",
                "--reverse",
                "--first-parent",
                "--format=\u{1e}%h %s",
                "--shortstat",
                &format!("{base}..HEAD"),
                "--",
            ],
            Mode::Background,
        )
        .await?;
    let text = String::from_utf8_lossy(&out);
    Ok(text
        .split('\u{1e}')
        .filter(|r| !r.trim().is_empty())
        .filter_map(|rec| {
            let mut lines = rec.lines();
            let head = lines.next()?;
            let (id, subject) = head.split_once(' ').unwrap_or((head, ""));
            let files = lines
                .find_map(|l| l.trim().split(' ').next()?.parse().ok())
                .unwrap_or(0);
            Some(Commit {
                id: id.to_string(),
                subject: subject.to_string(),
                files,
            })
        })
        .collect())
}

pub fn request(commits: &[Commit]) -> Request {
    let list: String = commits
        .iter()
        .map(|c| format!("{} {} ({} files)\n", c.id, c.subject, c.files))
        .collect();
    Request {
        task: Task::RebasePlan,
        input: super::compose(INSTRUCTIONS, &[("commits", &list)]),
        schema: SCHEMA,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pick,
    Squash,
    Fixup,
    Reword,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub id: String,
    pub action: Action,
    pub message: Option<String>,
    /// Claude suggested dropping it: shown, never chosen for the user.
    pub drop_suggested: bool,
    pub reason: String,
}

/// Reads the plan against the list: every commit exactly once, ids matched by prefix either
/// way (short or full), the first step never folded into nothing.
pub fn parse(v: &Value, commits: &[Commit]) -> Result<Vec<Step>, AiError> {
    let bad = |d: String| AiError::new(ErrorKind::NoStructuredOutput, d);
    let list = v
        .get("steps")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("Claude's answer has no \"steps\".".into()))?;
    let mut out: Vec<Step> = Vec::new();
    for s in list {
        let id = s.get("id").and_then(Value::as_str).unwrap_or("").trim();
        let c = commits
            .iter()
            .find(|c| !id.is_empty() && (c.id.starts_with(id) || id.starts_with(&c.id)))
            .ok_or_else(|| bad(format!("Claude named a commit not in the list ({id}).")))?;
        if out.iter().any(|o| o.id == c.id) {
            return Err(bad(format!("Claude named {} twice.", c.id)));
        }
        let raw = s.get("action").and_then(Value::as_str).unwrap_or("pick");
        let (action, drop_suggested) = match raw {
            "squash" => (Action::Squash, false),
            "fixup" => (Action::Fixup, false),
            "reword" => (Action::Reword, false),
            "drop" => (Action::Pick, true),
            _ => (Action::Pick, false),
        };
        out.push(Step {
            id: c.id.clone(),
            action,
            message: s
                .get("message")
                .and_then(Value::as_str)
                .map(|m| m.trim().to_string())
                .filter(|m| !m.is_empty()),
            drop_suggested,
            reason: s
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string(),
        });
    }
    if out.len() != commits.len() {
        return Err(bad("Claude's plan does not name every commit once.".into()));
    }
    if let Some(first) = out.first_mut()
        && matches!(first.action, Action::Squash | Action::Fixup)
    {
        first.action = Action::Pick;
    }
    Ok(out)
}

/// The plan in git's todo format (`git-eze-cli rebase REV -i --todo FILE` reads it). A reword's
/// new subject and a suggested drop are listed after the todo as comments: a todo cannot carry
/// the first, and the second is the user's choice.
pub fn todo(steps: &[Step], commits: &[Commit]) -> String {
    let mut out = String::new();
    for s in steps {
        let word = match s.action {
            Action::Pick => "pick",
            Action::Squash => "squash",
            Action::Fixup => "fixup",
            Action::Reword => "reword",
        };
        let subject = commits
            .iter()
            .find(|c| c.id == s.id)
            .map(|c| c.subject.as_str())
            .unwrap_or("");
        out.push_str(&format!("{word} {} {subject}\n", s.id));
    }
    for s in steps {
        if s.drop_suggested {
            out.push_str(&format!(
                "# {}: Claude suggests dropping it: {}\n",
                s.id, s.reason
            ));
        }
        if let Some(m) = &s.message {
            out.push_str(&format!("# {}: suggested message: {m}\n", s.id));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{git, init, user_repo};
    use serde_json::json;

    fn commits() -> Vec<Commit> {
        ["aaa1111", "bbb2222", "ccc3333"]
            .iter()
            .enumerate()
            .map(|(i, id)| Commit {
                id: id.to_string(),
                subject: format!("s{i}"),
                files: 1,
            })
            .collect()
    }

    #[test]
    fn drop_is_never_preselected_and_ids_must_match() {
        let v = json!({"steps": [
            {"id": "aaa1111", "action": "pick"},
            {"id": "ccc3", "action": "fixup"},
            {"id": "bbb2222", "action": "drop", "reason": "reverted"}
        ]});
        let s = parse(&v, &commits()).unwrap();
        assert_eq!(s[1].id, "ccc3333");
        assert_eq!(s[1].action, Action::Fixup);
        assert_eq!(s[2].action, Action::Pick);
        assert!(s[2].drop_suggested);
        let t = todo(&s, &commits());
        assert!(t.starts_with("pick aaa1111 s0\nfixup ccc3333 s2\npick bbb2222 s1\n"));
        assert!(t.contains("# bbb2222: Claude suggests dropping it: reverted"));
        assert!(!t.lines().any(|l| l.starts_with("drop")));
    }

    #[test]
    fn unknown_missing_or_twice_is_refused_and_the_first_is_never_folded() {
        let c = commits();
        assert!(parse(&json!({"steps": [{"id": "zzz", "action": "pick"}]}), &c).is_err());
        assert!(parse(&json!({"steps": [{"id": "aaa1111", "action": "pick"}]}), &c).is_err());
        let twice = json!({"steps": [
            {"id": "aaa1111", "action": "pick"},
            {"id": "aaa1111", "action": "pick"},
            {"id": "bbb2222", "action": "pick"}
        ]});
        assert!(parse(&twice, &c).is_err());
        let s = parse(
            &json!({"steps": [
                {"id": "aaa1111", "action": "squash"},
                {"id": "bbb2222", "action": "pick"},
                {"id": "ccc3333", "action": "pick"}
            ]}),
            &c,
        )
        .unwrap();
        assert_eq!(s[0].action, Action::Pick);
    }

    #[test]
    fn gather_lists_commits_oldest_first_with_file_counts() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        init(d);
        let c = |m: &str| {
            git(
                d,
                &[
                    "-c",
                    "user.name=T",
                    "-c",
                    "user.email=t@e",
                    "commit",
                    "-q",
                    "-m",
                    m,
                ],
            )
        };
        std::fs::write(d.join("a"), "1").unwrap();
        git(d, &["add", "a"]);
        c("base");
        std::fs::write(d.join("a"), "2").unwrap();
        std::fs::write(d.join("b"), "2").unwrap();
        git(d, &["add", "a", "b"]);
        c("two files");
        std::fs::write(d.join("a"), "3").unwrap();
        git(d, &["add", "a"]);
        c("one file");
        let list = gather(&user_repo(d), "HEAD~2").wait().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].subject, "two files");
        assert_eq!(list[0].files, 2);
        assert_eq!(list[1].files, 1);
    }
}
