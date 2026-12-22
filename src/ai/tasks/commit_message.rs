//! Commit message (plan feature 1): a subject and body from the staged changes, in the
//! repository's own style or Conventional Commits. The user edits it before committing; nothing
//! is ever committed by this task.

use serde_json::Value;

use crate::ai::context::{self, Limits, Prepared};
use crate::ai::{AiError, Request, Task};
use crate::git::repo::Repo;
use crate::git::{GitError, Mode};

pub const SCHEMA: &str = r#"{"type":"object","properties":{"subject":{"type":"string","maxLength":72},"body":{"type":"string"},"type":{"type":"string"},"scope":{"type":"string"}},"required":["subject","body"],"additionalProperties":false}"#;

pub const INSTRUCTIONS: &str = "Write a git commit message for the staged changes in <diff>. \
The subject is one line of at most 72 characters, in the imperative mood, with no trailing full stop. \
The body explains what changed and why in plain sentences wrapped at 72 columns; leave it empty for a \
trivial change. Follow the style of the subjects in <recent-subjects> (capitalisation, prefixes, \
language). If <draft> is present, refine it rather than starting over. Files listed in <skipped> were \
held back for privacy; mention them only by name if needed.";

pub const CONVENTIONAL: &str = "Use Conventional Commits: the subject is `type(scope): summary` \
with type one of feat, fix, docs, style, refactor, perf, test, build, ci, chore or revert; scope \
optional. Also return type and scope.";

pub const SUBJECT_MAX: usize = 72;

/// Everything one commit-message call sends.
#[derive(Clone, Debug, Default)]
pub struct Input {
    pub staged: Prepared,
    pub subjects: Vec<String>,
    pub branch: Option<String>,
    pub conventional: bool,
    /// Text already in the commit box ("refine this").
    pub draft: String,
}

/// The branch's last 20 subjects, for their style. An unborn branch has none.
pub async fn recent_subjects(repo: &Repo) -> Vec<String> {
    let args = ["log", "--format=%s", "-20", "--no-color"];
    let out = repo.git.run_async(args, Mode::Background).await;
    let text = out.unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    text.lines().map(str::to_string).collect()
}

/// Reads the staged changes (filtered), the branch and its last 20 subjects.
pub async fn gather(
    repo: &Repo,
    limits: &Limits,
    conventional: bool,
    draft: &str,
) -> Result<Input, GitError> {
    let staged = context::filter(context::staged(repo).await?, limits);
    let subjects = recent_subjects(repo).await;
    let branch = repo
        .git
        .run_accepting_with_input_async(
            ["symbolic-ref", "--short", "-q", "HEAD"],
            Mode::Background,
            None,
            &[0, 1],
        )
        .await
        .ok()
        .map(|o| String::from_utf8_lossy(&o).trim().to_string())
        .filter(|b| !b.is_empty());
    Ok(Input {
        staged,
        subjects,
        branch,
        conventional,
        draft: draft.trim().to_string(),
    })
}

/// The request for `input`.
pub fn request(input: &Input) -> Request {
    let mut instructions = INSTRUCTIONS.to_string();
    if input.conventional {
        instructions.push(' ');
        instructions.push_str(CONVENTIONAL);
    }
    let skipped: String = input
        .staged
        .skipped
        .iter()
        .map(|s| format!("{}\n", s.path))
        .collect();
    let subjects = input.subjects.join("\n");
    let branch = input.branch.clone().unwrap_or_default();
    Request {
        task: Task::CommitMessage,
        input: super::compose(
            &instructions,
            &[
                ("branch", &branch),
                ("recent-subjects", &subjects),
                ("draft", &input.draft),
                ("skipped", &skipped),
                ("diff", &input.staged.text),
            ],
        ),
        schema: SCHEMA,
    }
}

/// A suggested commit message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub subject: String,
    pub body: String,
}

impl Message {
    /// Subject, a blank line, then the body (or the subject alone).
    pub fn text(&self) -> String {
        if self.body.is_empty() {
            self.subject.clone()
        } else {
            format!("{}\n\n{}", self.subject, self.body)
        }
    }
}

/// Reads the answer: the subject's first line, cut at a word to 72 characters; the body
/// trimmed (missing is empty).
pub fn parse(v: &Value) -> Result<Message, AiError> {
    let raw = super::str_field(v, "subject")?;
    let mut subject = raw.lines().next().unwrap_or("").trim().to_string();
    if subject.chars().count() > SUBJECT_MAX {
        let cut: String = subject.chars().take(SUBJECT_MAX).collect();
        subject = match cut.rfind(' ') {
            Some(i) if i > SUBJECT_MAX / 2 => cut[..i].to_string(),
            _ => cut,
        };
    }
    let subject = subject.trim_end_matches('.').trim_end().to_string();
    if subject.is_empty() {
        return Err(AiError::new(
            crate::ai::ErrorKind::NoStructuredOutput,
            "Claude returned an empty subject.",
        ));
    }
    let body = v
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(Message { subject, body })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::claude::ClaudeCli;
    use crate::ai::fake::FakeClaude;
    use crate::ai::{Profile, Provider};
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{git, init, user_repo};
    use serde_json::json;

    #[test]
    fn parse_plain_conventional_long_and_missing_body() {
        let m = parse(&json!({"subject": "Add the parser", "body": "Reads v2.\n"})).unwrap();
        assert_eq!(m.text(), "Add the parser\n\nReads v2.");
        let m = parse(&json!({"subject": "feat(ai): write messages", "body": "", "type": "feat"}))
            .unwrap();
        assert_eq!(m.text(), "feat(ai): write messages");
        let long =
            "Make the very long subject line that goes on and on past the limit of seventy two";
        let m = parse(&json!({"subject": long, "body": ""})).unwrap();
        assert!(m.subject.chars().count() <= SUBJECT_MAX);
        assert!(long.starts_with(&m.subject));
        let m = parse(&json!({"subject": "Fix it.\nsecond line"})).unwrap();
        assert_eq!(
            m,
            Message {
                subject: "Fix it".into(),
                body: String::new()
            }
        );
        assert!(parse(&json!({"body": "x"})).is_err());
        assert!(parse(&json!({"subject": "  "})).is_err());
    }

    #[test]
    fn end_to_end_with_the_fake_fills_a_message_and_commits_nothing() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("r");
        std::fs::create_dir(&d).unwrap();
        init(&d);
        std::fs::write(d.join("a.txt"), "one\n").unwrap();
        git(&d, &["add", "a.txt"]);
        git(
            &d,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@e",
                "commit",
                "-q",
                "-m",
                "Start the log",
            ],
        );
        std::fs::write(d.join("a.txt"), "one\nTWO-MARKER\n").unwrap();
        std::fs::write(d.join(".env"), "TOKEN=abc\n").unwrap();
        git(&d, &["add", "a.txt", ".env"]);
        let repo = user_repo(&d);
        let input = gather(&repo, &Limits::default(), true, "").wait().unwrap();
        assert_eq!(input.branch.as_deref(), Some("main"));
        let req = request(&input);
        assert!(req.input.contains(CONVENTIONAL));

        let fake = FakeClaude::new();
        fake.reply(include_str!("../claude/fixtures/stream-ok.jsonl"));
        let cli = ClaudeCli {
            program: fake.program.clone(),
            profile: Profile::default(),
            app_dir: fake.dir.path().join("work"),
            repo_dir: Some(d.clone()),
            cap_cost: false,
            log: repo.git.log.clone(),
        };
        let out = cli
            .run(&req, &mut |_| {}, &crate::git::runner::Progress::default())
            .wait()
            .unwrap();
        let m = parse(&out.json).unwrap();
        assert_eq!(m.subject, "Add the status parser");
        let stdin = fake.stdin();
        assert!(stdin.contains("TWO-MARKER"), "the staged diff is sent");
        assert!(stdin.contains("Start the log"), "recent subjects are sent");
        assert!(!stdin.contains("TOKEN=abc"), "a .env file never is");
        // Nothing was committed: HEAD still has one commit and a.txt is still staged.
        assert_eq!(git(&d, &["rev-list", "--count", "HEAD"]).trim(), "1");
        assert!(git(&d, &["diff", "--staged", "--name-only"]).contains("a.txt"));
    }
}
