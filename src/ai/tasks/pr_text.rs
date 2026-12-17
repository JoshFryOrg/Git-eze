//! Pull request title and description (plan feature 4): the commits on the branch and their
//! filtered diff, and the repository's pull request template when it has one. The app's own
//! "Start a pull request" creates it through `gh` as before.

use serde_json::Value;

use crate::ai::context::{self, Limits, Prepared};
use crate::ai::{AiError, Request, Task};
use crate::git::repo::Repo;
use crate::git::{GitError, Mode};

pub const SCHEMA: &str = r#"{"type":"object","properties":{"title":{"type":"string","maxLength":100},"body":{"type":"string"}},"required":["title","body"],"additionalProperties":false}"#;

pub const INSTRUCTIONS: &str = "Write a pull request title and description for the commits in \
<commits> and the changes in <diff>. The title is one short line. The body is GitHub Markdown: \
what changed and why, then anything a reviewer should check. If <template> is present, fill in \
its sections instead of inventing your own.";

#[derive(Clone, Debug, Default)]
pub struct Input {
    pub base: String,
    pub head: String,
    pub commits: String,
    pub diff: Prepared,
    pub template: String,
}

/// The template files GitHub reads, in its order.
const TEMPLATES: [&str; 3] = [
    ".github/PULL_REQUEST_TEMPLATE.md",
    ".github/pull_request_template.md",
    "PULL_REQUEST_TEMPLATE.md",
];

pub async fn gather(
    repo: &Repo,
    base: &str,
    head: &str,
    limits: &Limits,
) -> Result<Input, GitError> {
    let commits = context::messages(repo, &format!("{base}..{head}"), 50).await?;
    let mb = repo
        .git
        .run_async(["merge-base", base, head], Mode::Background)
        .await?;
    let mb = String::from_utf8_lossy(&mb).trim().to_string();
    let diff = context::filter(context::changes(repo, &[&mb, head]).await?, limits);
    let template = TEMPLATES
        .iter()
        .find_map(|t| std::fs::read_to_string(repo.root.join(t)).ok())
        .unwrap_or_default();
    Ok(Input {
        base: base.into(),
        head: head.into(),
        commits,
        diff,
        template,
    })
}

pub fn request(i: &Input) -> Request {
    Request {
        task: Task::PrText,
        input: super::compose(
            INSTRUCTIONS,
            &[
                ("base", &i.base),
                ("head", &i.head),
                ("template", &i.template),
                ("commits", &i.commits),
                ("diff", &i.diff.text),
            ],
        ),
        schema: SCHEMA,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrText {
    pub title: String,
    pub body: String,
}

pub fn parse(v: &Value) -> Result<PrText, AiError> {
    let title = super::str_field(v, "title")?
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if title.is_empty() {
        return Err(AiError::new(
            crate::ai::ErrorKind::NoStructuredOutput,
            "Claude returned an empty title.",
        ));
    }
    Ok(PrText {
        title,
        body: super::str_field(v, "body")?.trim().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{git, init, user_repo};
    use serde_json::json;

    #[test]
    fn parse_takes_the_first_title_line() {
        let p = parse(&json!({"title": "Add search\nmore", "body": " ## Why\n"})).unwrap();
        assert_eq!(p.title, "Add search");
        assert_eq!(p.body, "## Why");
        assert!(parse(&json!({"title": " ", "body": ""})).is_err());
    }

    #[test]
    fn gather_reads_commits_diff_and_template() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("r");
        std::fs::create_dir(&d).unwrap();
        init(&d);
        let c = |m: &str| {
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
                    m,
                ],
            )
        };
        std::fs::create_dir(d.join(".github")).unwrap();
        std::fs::write(d.join(".github/PULL_REQUEST_TEMPLATE.md"), "## Summary\n").unwrap();
        git(&d, &["add", "."]);
        c("base");
        git(&d, &["checkout", "-q", "-b", "feat"]);
        std::fs::write(d.join("x.rs"), "fn x() {}\n").unwrap();
        git(&d, &["add", "x.rs"]);
        c("Add x");
        let i = gather(&user_repo(&d), "main", "feat", &Limits::default())
            .wait()
            .unwrap();
        assert!(i.commits.contains("Add x"));
        assert!(!i.commits.contains("base"));
        assert!(i.diff.text.contains("+fn x()"));
        assert_eq!(i.template, "## Summary\n");
    }
}
